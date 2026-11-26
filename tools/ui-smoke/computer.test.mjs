// Desktop computer-control tests.
//
// Run from the repository root:
//   node --test tools/ui-smoke/computer.test.mjs

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";

const moduleUrl = new URL(
  "../../crates/xeloxy-ui/src/assets/modules/computer.js",
  import.meta.url,
);
const {
  COMPUTER_ACTIONS,
  COMPUTER_COMMANDS,
  COMPUTER_LABELS,
  computerClusterHtml,
  computerStateText,
  desktopShellAvailable,
  invokeComputer,
  normalizeComputer,
} = await import(moduleUrl.href);

/* A stand-in for the desktop shell, so the controls can be drawn in a
 * plain Node process. */
function withShell(run) {
  const previous = globalThis.window;
  globalThis.window = {
    __TAURI__: {
      core: {
        invoke: async () => ({
          available: true,
          code: "ok",
          message: "The computer session is open.",
          app: "notepad",
          paused: false,
          window: { width: 1280, height: 720 },
          members: [{ displayName: "XELOXY", app: "computer", state: "working" }],
        }),
      },
    },
  };
  try {
    return run();
  } finally {
    if (previous === undefined) delete globalThis.window;
    else globalThis.window = previous;
  }
}

test("the computer module is registered with the interface", async () => {
  const lib = await readFile(
    new URL("../../crates/xeloxy-ui/src/lib.rs", import.meta.url),
    "utf8",
  );
  assert.match(
    lib,
    /\("computer\.js", include_str!\("assets\/modules\/computer\.js"\)\)/,
  );
});

test("the shell answers six named commands", () => {
  assert.deepEqual(COMPUTER_COMMANDS, {
    snapshot: "computer_snapshot",
    crew: "computer_crew",
    takeover: "computer_takeover",
    giveBack: "computer_continue",
    stopSession: "computer_stop",
    endTurn: "computer_end_turn",
  });
});

test("the four controls are named, and are not the chat's Stop or the Rig's Continue", () => {
  const labels = Object.values(COMPUTER_LABELS);
  assert.deepEqual(labels, [
    "Take over",
    "Give back",
    "End computer session",
    "End agent turn",
  ]);
  assert.equal(new Set(labels).size, labels.length);
  for (const label of labels) {
    assert.notEqual(label, "Stop");
    assert.notEqual(label, "Continue");
  }
  const actions = Object.values(COMPUTER_ACTIONS);
  assert.equal(new Set(actions).size, actions.length);
  for (const action of actions) {
    assert.notEqual(action, "stop");
    assert.notEqual(action, "send");
  }
});

test("the controls stay hidden and do not throw without the desktop shell", async () => {
  assert.equal(desktopShellAvailable(), false);
  assert.equal(
    computerClusterHtml(normalizeComputer({ available: true, code: "ok" })),
    "",
  );
  const answer = await invokeComputer(COMPUTER_COMMANDS.snapshot, "conversation-1");
  assert.equal(answer.ok, false);
  assert.equal(answer.code, "not_available");
  assert.equal(typeof answer.message, "string");
});

test("the cluster carries four keyboard-reachable controls", async () => {
  await withShell(async () => {
    assert.equal(desktopShellAvailable(), true);
    const html = computerClusterHtml(
      normalizeComputer({
        available: true,
        code: "ok",
        app: "notepad",
        members: [
          { displayName: "XELOXY", app: "computer", state: "working" },
        ],
      }),
    );
    assert.match(html, /aria-label="Computer controls"/);
    for (const label of Object.values(COMPUTER_LABELS)) {
      assert.ok(html.includes(`aria-label="${label}"`), label);
      assert.ok(html.includes(`>${label}</button>`), label);
    }
    assert.match(html, /data-a="computertakeover"/);
    assert.match(html, /data-a="computergiveback"/);
    assert.match(html, /data-a="computerendturn"/);
    assert.match(html, /data-a="computerstop"/);
    /* The crew is shown by name, application and state, and by nothing
       else: the ids behind them stay in the desktop shell. */
    assert.match(html, /<b>XELOXY<\/b>/);
    assert.match(html, /cmpt-member-state--working/);
    assert.doesNotMatch(html, /native_session_id|nativeSessionId|trusted_session_id|lease_id/);
  });
});

test("a busy cluster says so and keeps the controls out of reach", async () => {
  await withShell(async () => {
    const html = computerClusterHtml({
      ...normalizeComputer({ available: true, code: "ok" }),
      busy: "computer_takeover",
    });
    assert.match(html, /aria-busy="true"/);
    assert.match(html, /data-a="computertakeover"[^>]*disabled/);
    assert.match(html, /data-a="computerstop"[^>]*disabled/);
  });
});

test("the cluster says who has the computer", async () => {
  await withShell(async () => {
    assert.equal(
      computerStateText(normalizeComputer({ available: true, code: "ok" })),
      "The agent has the computer",
    );
    assert.equal(
      computerStateText(
        normalizeComputer({ available: true, code: "ok", paused: true }),
      ),
      "You have the computer",
    );
    assert.equal(
      computerStateText(
        normalizeComputer({
          available: true,
          code: "not_available",
          message: "This conversation has no computer session.",
        }),
      ),
      "This conversation has no computer session.",
    );
    assert.equal(
      computerStateText(normalizeComputer({ available: false, code: "" })),
      "",
    );
  });
});
