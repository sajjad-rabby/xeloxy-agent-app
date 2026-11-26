// Local disassembler frontend tests.
//
// Run from the repository root:
//   node --test tools/ui-smoke/disassembler.test.mjs

import assert from "node:assert/strict";
import test from "node:test";

const moduleUrl = new URL(
  "../../crates/xeloxy-ui/src/assets/modules/disassembler.js",
  import.meta.url,
);
const toolsUrl = new URL(
  "../../crates/xeloxy-ui/src/assets/modules/views/tools.js",
  import.meta.url,
);
const stateUrl = new URL(
  "../../crates/xeloxy-ui/src/assets/modules/state.js",
  import.meta.url,
);

const {
  disassemblerAddress,
  disassemblerBytes,
  disassemblerFileSize,
  disassemblerPage,
  disassemblerPageCount,
  executableFiles,
  normalizeDisassembly,
} = await import(moduleUrl.href);
const { tools } = await import(toolsUrl.href);
const { state } = await import(stateUrl.href);

test("the API result is normalized without losing instruction fields", () => {
  const result = normalizeDisassembly({
    ok: true,
    result: {
      format: "pe",
      architecture: "x64",
      file_size: 1024,
      sha256: "abc123",
      header: { sections: [] },
      instructions: [
        {
          address: 0x401000,
          offset: 0x200,
          bytes: [0x48, 0xc7, 0xc0],
          mnemonic: "mov",
          operands: "rax, 2Ah",
          size: 3,
        },
      ],
      truncated: false,
      total_instructions: 1,
      returned_instructions: 1,
    },
  });
  assert.equal(result.architecture, "x64");
  assert.equal(result.instructions[0].mnemonic, "mov");
  assert.equal(result.instructions[0].bytes.length, 3);
});

test("only PE executables are offered from the workspace tree", () => {
  const files = executableFiles({
    kind: "directory",
    children: [
      { kind: "file", name: "app.exe", path: "bin/app.exe", size: 40 },
      { kind: "file", name: "library.dll", path: "lib/library.dll", size: 50 },
      { kind: "file", name: "notes.txt", path: "notes.txt", size: 10 },
      {
        kind: "directory",
        children: [
          { kind: "file", name: "nested.exe", path: "tools/nested.exe", size: 60 },
        ],
      },
    ],
  });
  assert.deepEqual(
    files.map((file) => file.path),
    ["bin/app.exe", "lib/library.dll", "tools/nested.exe"],
  );
});

test("instruction pagination stays inside the loaded result", () => {
  const instructions = Array.from({ length: 25 }, (_, index) => ({
    address: index,
    offset: index,
    bytes: [0x90],
    mnemonic: "nop",
    operands: "",
    size: 1,
  }));
  const result = { instructions };
  assert.equal(disassemblerPageCount(25, 10), 3);
  const page = disassemblerPage(result, 2, 10);
  assert.equal(page.page, 2);
  assert.equal(page.instructions.length, 5);
  assert.equal(page.end, 25);
  assert.equal(disassemblerPage(result, 99, 10).page, 2);
});

test("addresses and instruction bytes use readable hexadecimal", () => {
  assert.equal(disassemblerAddress(0x401000), "0x0000000000401000");
  assert.equal(disassemblerBytes([0x00, 0x0f, 0xff]), "00 0F FF");
  assert.equal(disassemblerFileSize(1536), "1.5 KB");
});

test("the rendered instruction table escapes binary-derived text", () => {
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
        key: 1,
        n: "Workspace",
        path: "C:\\workspace",
        chats: [],
        unbound: false,
      },
    ];
    state.disasm = {
      folder: "C:\\workspace",
      path: "sample.exe",
      files: [],
      treeLoaded: true,
      result: normalizeDisassembly({
        format: "pe",
        architecture: "x86",
        file_size: 20,
        sha256: "deadbeef",
        header: {
          entry_point_rva: 0x1000,
          image_base: 0x400000,
          sections: [],
        },
        instructions: [
          {
            address: 0x401000,
            offset: 0x200,
            bytes: [0x90],
            mnemonic: "<script>",
            operands: "alert('x')",
            size: 1,
          },
        ],
        truncated: false,
        total_instructions: 1,
        returned_instructions: 1,
      }),
      error: "",
      loading: false,
      page: 0,
      pageSize: 100,
      picker: false,
      capabilities: null,
    };
    const html = tools();
    assert.ok(!html.includes("<script>"));
    assert.ok(html.includes("&" + "lt;script&" + "gt;"));
  } finally {
    state.view = previous.view;
    state.toolsSub = previous.toolsSub;
    state.mcpSel = previous.mcpSel;
    state.ws = previous.ws;
    state.disasm = previous.disasm;
  }
});
