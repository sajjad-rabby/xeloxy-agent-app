// Local disassembler frontend tests.
//
// Run from the repository root:
//   node --test tools/ui-smoke/disassembler.test.mjs

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";

const moduleUrl = new URL(
  "../../crates/xeloxy-ui/src/assets/modules/disassembler.js",
  import.meta.url,
);
const stateUrl = new URL(
  "../../crates/xeloxy-ui/src/assets/modules/state.js",
  import.meta.url,
);
const actionsUrl = new URL(
  "../../crates/xeloxy-ui/src/assets/modules/actions.js",
  import.meta.url,
);
const appUrl = new URL(
  "../../crates/xeloxy-ui/src/assets/app.js",
  import.meta.url,
);
const toolsUrl = new URL(
  "../../crates/xeloxy-ui/src/assets/modules/views/tools.js",
  import.meta.url,
);

const {
  disassemblerCanRun,
  disassemblerErrorMessage,
  disassemblerInstructionRows,
  disassemblerPage,
  disassemblerPageCount,
  disassemblerTruncationNote,
  disassemblerWorkspaceFolder,
  executeDisassembly,
} = await import(moduleUrl.href);
const { state } = await import(stateUrl.href);
const { tools } = await import(toolsUrl.href);
const actionsSource = await readFile(actionsUrl, "utf8");
const appSource = await readFile(appUrl, "utf8");
const toolsSource = await readFile(toolsUrl, "utf8");

function emptyDisasm(overrides = {}) {
  return {
    folder: "",
    path: "",
    result: null,
    page: 0,
    pageSize: 100,
    loading: false,
    error: "",
    ...overrides,
  };
}

test("empty input does not make a disassembly request", async () => {
  let requests = 0;
  const disasm = emptyDisasm();
  const outcome = await executeDisassembly(disasm, async () => {
    requests += 1;
    return { ok: true, result: { instructions: [] } };
  });

  assert.equal(requests, 0);
  assert.equal(outcome.requested, false);
  assert.equal(disasm.loading, false);
  assert.match(disasm.error, /Choose a workspace and enter a file path/);
});

test("a successful result is stored unchanged and resets the page", async () => {
  const result = {
    format: "pe",
    architecture: "x64",
    file_size: 1024,
    sha256: "abc123",
    header: null,
    instructions: [],
    truncated: false,
    reason: null,
    total_instructions: 0,
    returned_instructions: 0,
  };
  const disasm = emptyDisasm({ folder: "C:\\work", path: "sample.exe", page: 7 });
  let request = null;
  const outcome = await executeDisassembly(disasm, async (folder, path) => {
    request = { folder, path };
    return { ok: true, result };
  });

  assert.deepEqual(request, { folder: "C:\\work", path: "sample.exe" });
  assert.equal(outcome.requested, true);
  assert.equal(disasm.result, result);
  assert.equal(disasm.page, 0);
  assert.equal(disasm.loading, false);
  assert.equal(disasm.error, "");
});

test("one in-flight disassembly cannot be started twice", async () => {
  let requests = 0;
  let release;
  const gate = new Promise((resolve) => {
    release = resolve;
  });
  const disasm = emptyDisasm({ folder: "C:\\work", path: "sample.exe" });
  const request = async () => {
    requests += 1;
    await gate;
    return { ok: true, result: { instructions: [] } };
  };

  const first = executeDisassembly(disasm, request);
  const second = await executeDisassembly(disasm, request);

  assert.equal(requests, 1);
  assert.equal(second.requested, false);
  release();
  await first;
  assert.equal(disasm.loading, false);
});

test("a bound workspace key resolves to its folder path", () => {
  const workspaces = [
    { key: 7, path: "C:\\work", unbound: false },
    { key: 8, path: "C:\\other", unbound: true },
  ];

  assert.equal(disassemblerWorkspaceFolder(workspaces, "7"), "C:\\work");
  assert.equal(disassemblerWorkspaceFolder(workspaces, "8"), "");
  assert.equal(disassemblerWorkspaceFolder(workspaces, "missing"), "");
});

test("the Disassemble command follows folder, path, and loading state", () => {
  assert.equal(disassemblerCanRun(emptyDisasm()), false);
  assert.equal(disassemblerCanRun(emptyDisasm({ folder: "C:\\work" })), false);
  assert.equal(
    disassemblerCanRun(emptyDisasm({ folder: "C:\\work", path: "sample.exe" })),
    true,
  );
  assert.equal(
    disassemblerCanRun(
      emptyDisasm({ folder: "C:\\work", path: "sample.exe", loading: true }),
    ),
    false,
  );
});

test("client-side pagination stays inside the result bounds", () => {
  const instructions = Array.from({ length: 250 }, (_, index) => ({ address: index }));
  const result = { instructions };

  assert.equal(disassemblerPageCount(instructions.length, 100), 3);
  assert.equal(disassemblerPage(result, -20, 100).page, 0);
  assert.equal(disassemblerPage(result, 99, 100).page, 2);
  assert.equal(disassemblerPage(result, 2, 100).instructions.length, 50);
  assert.equal(disassemblerPage(result, 0, 50).pageCount, 5);
});

test("instruction output is escaped before it reaches the table", () => {
  const html = disassemblerInstructionRows({
    instructions: [
      {
        address: 4096,
        offset: 512,
        bytes: [0, 255],
        mnemonic: '<script>alert("x")</script>',
        operands: '<img src=x onerror=alert(1)>',
        size: 2,
      },
    ],
  });
  const amp = String.fromCharCode(38);

  assert.doesNotMatch(html, /<script>/);
  assert.doesNotMatch(html, /<img\b/);
  assert.ok(html.includes(`${amp}lt;script${amp}gt;`));
  assert.ok(html.includes(`${amp}lt;img src=x onerror=alert(1)${amp}gt;`));
});

test("a truncated result explains that more instructions are available", () => {
  const html = disassemblerTruncationNote({ truncated: true, reason: "<limit>" });
  const amp = String.fromCharCode(38);

  assert.match(html, /More instructions available \(truncated by limit\)/);
  assert.doesNotMatch(html, /<limit>/);
  assert.ok(html.includes(`${amp}lt;limit${amp}gt;`));
  assert.equal(disassemblerTruncationNote({ truncated: false }), "");
});

test("the rendered disassembler shows metadata and escapes backend output", () => {
  const previous = {
    view: state.view,
    toolsSub: state.toolsSub,
    mcpSel: state.mcpSel,
    ws: state.ws,
    disasm: state.disasm,
  };
  try {
    state.view = "tools";
    state.toolsSub = "disasm";
    state.mcpSel = 0;
    state.ws = [
      {
        key: 42,
        n: "Workspace",
        path: "C:\\workspace",
        chats: [],
        unbound: false,
      },
    ];
    state.disasm = {
      folder: "C:\\workspace",
      path: "sample.exe",
      result: {
        format: "pe",
        architecture: "x64",
        file_size: 1024,
        sha256: "abc123",
        header: {
          entry_point_rva: 0x1000,
          image_base: 0x400000,
          sections: [
            {
              name: "<section>",
              virtual_address: 0x1000,
              virtual_size: 0x200,
              raw_offset: 0x400,
              raw_size: 0x200,
              executable: true,
            },
          ],
        },
        instructions: [
          {
            address: 0x401000,
            offset: 0x400,
            bytes: [0x90],
            mnemonic: "<script>",
            operands: "alert('x')",
            size: 1,
          },
        ],
        truncated: false,
        reason: null,
        total_instructions: 1,
        returned_instructions: 1,
      },
      page: 0,
      pageSize: 100,
      loading: false,
      error: "",
    };

    const html = tools();
    const amp = String.fromCharCode(38);
    assert.ok(html.includes("x64"));
    assert.ok(html.includes("1.0 KB"));
    assert.ok(html.includes("0x0000000000001000"));
    assert.ok(html.includes('<option value="42" selected>Workspace</option>'));
    assert.ok(html.includes(`${amp}lt;section${amp}gt;`));
    assert.ok(html.includes(`${amp}lt;script${amp}gt;`));
    assert.doesNotMatch(html, /<script>|<section>/);
  } finally {
    state.view = previous.view;
    state.toolsSub = previous.toolsSub;
    state.mcpSel = previous.mcpSel;
    state.ws = previous.ws;
    state.disasm = previous.disasm;
  }
});

test("request failures map to safe plain-language messages", () => {
  assert.equal(
    disassemblerErrorMessage({ status: 0 }),
    "The local server could not be reached.",
  );
  assert.equal(
    disassemblerErrorMessage({ status: 403 }),
    "That file is outside your workspace or cannot be read.",
  );
  assert.equal(
    disassemblerErrorMessage({ status: 413 }),
    "That file is too large to disassemble.",
  );

  const malformed = disassemblerErrorMessage({
    status: 400,
    message: "C:\\outside\\secret.exe could not be read",
  });
  assert.match(malformed, /^That file could not be disassembled:/);
  assert.doesNotMatch(malformed, /outside|secret\.exe/);

  const internal = disassemblerErrorMessage({
    status: 500,
    message: "thread panicked at C:\\outside\\secret.exe",
  });
  assert.match(internal, /^That file could not be disassembled:/);
  assert.doesNotMatch(internal, /outside|secret\.exe|panicked/);
});

test("the store and action map follow the disassembler contract", () => {
  assert.equal(state.toolsSub, null);
  assert.deepEqual(Object.keys(state.disasm), [
    "folder",
    "path",
    "result",
    "page",
    "pageSize",
    "loading",
    "error",
  ]);
  assert.equal(state.disasm.pageSize, 100);

  const start = actionsSource.indexOf("/* ---- local disassembler ---- */");
  const end = actionsSource.indexOf("/* ---- MCP ---- */", start);
  const section = actionsSource.slice(start, end);
  assert.match(section, /toolsSub\(value\)/);
  assert.match(section, /disasmSetPath\(value\)/);
  assert.match(section, /disassemblerWorkspaceFolder\(state\.ws, value\)/);
  assert.match(section, /async disasmRun\(\)/);
  assert.match(section, /disasmPage\(delta\)/);
  assert.match(section, /disasmSetPageSize\(value\)/);
  assert.match(section, /disasmClear\(\)/);
  assert.match(section, /api\("\/api\/disassemble"/);
  assert.match(section, /body:\s*\{\s*folder,\s*path\s*\}/);
  assert.doesNotMatch(section, /workspace\/pick-folder|workspace\/tree/);
});

test("the Tools sub-view uses the required dispatch names and table headers", () => {
  for (const action of [
    "toolsSub",
    "disasmSetFolder",
    "disasmSetPath",
    "disasmRun",
    "disasmPage",
    "disasmSetPageSize",
    "disasmClear",
  ]) {
    assert.ok(toolsSource.includes(`data-a="${action}"`), `${action} is not dispatched`);
  }
  for (const header of [
    "Address",
    "Offset",
    "Bytes",
    "Mnemonic",
    "Operands",
    "Size",
  ]) {
    assert.ok(toolsSource.includes(`<th scope="col">${header}</th>`), `${header} is missing`);
  }
  assert.match(toolsSource, /role="alert"/);
  assert.match(toolsSource, /<th scope="col">Name<\/th><th scope="col">VA<\/th><th scope="col">Size<\/th><th scope="col">Executable<\/th>/);
});

test("the app dispatches selects on change and redraws the path input", () => {
  assert.match(appSource, /target\.tagName === "SELECT"/);
  assert.match(appSource, /action === "disasmSetFolder"/);
  assert.match(appSource, /action === "disasmSetPageSize"/);

  const start = appSource.indexOf('if (name === "disasmSetPath")');
  const end = appSource.indexOf("/* The fields in a sheet", start);
  const section = appSource.slice(start, end);
  assert.match(section, /actions\.disasmSetPath\(event\.target\.value\)/);
  assert.match(section, /render\(\)/);
  assert.match(section, /setSelectionRange/);
});
