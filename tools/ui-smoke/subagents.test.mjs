// Child-agent tracker tests.
//
// Run from the repository root:
//   node --test tools/ui-smoke/subagents.test.mjs

import assert from "node:assert/strict";
import test from "node:test";

const moduleUrl = new URL(
  "../../crates/xeloxy-ui/src/assets/modules/subagents.js",
  import.meta.url,
);
const {
  normalizeSubagents,
  subagentSummary,
  subagentStatusText,
  subagentTrackerHtml,
  subagentDetailHtml,
} = await import(moduleUrl.href);

test("current-turn children are shown before earlier children", () => {
  const children = normalizeSubagents({
    children: [
      { id: "old", title: "Earlier", status: "done", current_turn: false },
      { id: "current-a", title: "First", status: "working", current_turn: true },
      { id: "current-b", title: "Second", status: "attention", current_turn: true },
    ],
  });
  assert.deepEqual(children.map((child) => child.id), ["current-a", "current-b", "old"]);
});

test("an engine outcome becomes a tracker status", () => {
  const children = normalizeSubagents([
    { id: "failed", outcome: "failed" },
    { id: "stopped", outcome: "interrupted" },
    { id: "done", outcome: "succeeded" },
  ]);
  assert.deepEqual(children.map((child) => child.status), ["error", "stopped", "done"]);
  assert.equal(subagentStatusText(children[0]), "Failed");
  assert.equal(subagentStatusText(children[1]), "Stopped");
  assert.equal(subagentStatusText(children[2]), "Done");
});

test("the summary names only the states that need attention", () => {
  const summary = subagentSummary([
    { status: "attention" },
    { status: "working" },
    { status: "error" },
    { status: "done" },
    { status: "stopped" },
  ]);
  assert.deepEqual(summary.map((entry) => entry.text), [
    "1 needs you",
    "1 working",
    "1 failed",
    "2 done",
  ]);
});

test("the tracker exposes accessible open and stop controls", () => {
  const html = subagentTrackerHtml(
    [
      {
        id: "child-1",
        agent: "Reviewer",
        title: "Review the change",
        status: "working",
        current_turn: true,
        can_stop: true,
      },
    ],
    { expanded: true },
  );
  assert.match(html, /aria-label="Child agents"/);
  assert.match(html, /aria-expanded="true"/);
  assert.match(html, /data-a="substop" data-v="child-1"/);
  assert.match(html, /data-a="subopen" data-v="child-1"/);
  assert.match(html, /aria-label="Stop Reviewer"/);
  assert.match(html, /aria-label="Open Reviewer chat"/);
});

test("child transcript text is escaped", () => {
  const html = subagentDetailHtml({
    child: { id: "child-1", agent: "Reviewer", title: "Review" },
    messages: [{ role: "assistant", content: "<script>alert(1)</script>" }],
  });
  assert.doesNotMatch(html, /<script>/);
  assert.match(html, /\u0026lt;script\u0026gt;/);
});
