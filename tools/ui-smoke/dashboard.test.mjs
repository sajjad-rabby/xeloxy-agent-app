import assert from "node:assert/strict";
import test from "node:test";
import { state } from "../../crates/xeloxy-ui/src/assets/modules/state.js";
import { conversationSeries, dash, providerGroups } from "../../crates/xeloxy-ui/src/assets/modules/views/dashboard.js";

test("daily totals use local creation dates across the year boundary, not last activity", () => {
  const now = new Date(2026, 0, 3, 12);
  const chats = [
    { createdAt: new Date(2025, 11, 27, 23, 59).getTime(), updatedAt: now.getTime() },
    { createdAt: new Date(2025, 11, 28).getTime() },
    { createdAt: new Date(2025, 11, 31, 23, 59).getTime() },
    { createdAt: new Date(2026, 0, 1).getTime() },
    { createdAt: now.getTime() },
    { createdAt: now.getTime() + 1000 },
    { updatedAt: now.getTime() },
  ];
  const series = conversationSeries(chats, 7, now);
  assert.deepEqual(series.map((day) => day.count), [1, 0, 0, 1, 1, 0, 1]);
  assert.equal(conversationSeries(chats, 14, now).reduce((sum, day) => sum + day.count, 0), 5);
});

test("the model ring groups by provider and preserves totals when combining small groups", () => {
  const models = ["A", "A", "A", "B", "B", "C", "D", "E"].map((pid) => ({ pid, p: pid }));
  assert.deepEqual(providerGroups(models), [
    { name: "A", count: 3 }, { name: "B", count: 2 }, { name: "C", count: 1 },
    { name: "Other providers", count: 2 },
  ]);
  assert.deepEqual(providerGroups([]), []);
});

test("empty dashboard shows zero activity for each selectable range", () => {
  for (const days of [7, 14, 30]) {
    state.dashboardDays = days;
    const html = dash();
    assert.equal(html.match(/class="dash-sample"/g).length, days);
    assert.match(html, /0 new conversations/);
    assert.match(html, /No models available/);
    assert.doesNotMatch(html, /NaN|Infinity|<polygon|data-a="appr"/);
  }
});

test("recent sessions are ordered by update time and dynamic dashboard content is escaped", () => {
  const text = '"><img src=x>';
  state.ws = [{ chats: [{ id: "old", t: "Older", updatedAt: 1 }, { id: "new", t: text, updatedAt: 2 }] }];
  state.taskDraft = { tdt: text, tdy: "alarm" };
  state.models = [{ p: text }];
  state.engines = { rig: { reason: text } };
  state.approvals = [{ id: "open", summary: text }, { id: "closed", state: "abandoned" }];
  const html = dash();
  assert.doesNotMatch(html, /<img/);
  assert.match(html, /data-a="chat" data-v="new"[\s\S]*data-a="chat" data-v="old"/);
  assert.match(html, /value="alarm" selected/);
  assert.match(html, /data-a="apprd" data-v="closed"/);
  assert.doesNotMatch(html, /data-a="appr" data-v="closed"/);
  assert.equal(html.match(/data-a="appr" data-v="open"/g).length, 3);
});
