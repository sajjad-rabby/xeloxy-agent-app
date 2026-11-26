// Typed send, queue, steer, and durable follow-up tests.
//
// Run from the repository root:
//   node --test tools/ui-smoke/followups.test.mjs

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";

const moduleUrl = new URL(
  "../../crates/xeloxy-ui/src/assets/modules/followups.js",
  import.meta.url,
);
const actionsUrl = new URL(
  "../../crates/xeloxy-ui/src/assets/modules/actions.js",
  import.meta.url,
);
const loaderUrl = new URL(
  "../../crates/xeloxy-ui/src/assets/modules/loader.js",
  import.meta.url,
);
const {
  applyChatDone,
  applyChatStarted,
  classifyChatReply,
  followUpItemPath,
  followUpRailHtml,
  followUpReadCanReuse,
  queueRefreshTrigger,
  resolveDelivery,
} = await import(moduleUrl.href);
const actionsSource = await readFile(actionsUrl, "utf8");
const loaderSource = await readFile(loaderUrl, "utf8");

test("a plain send becomes a queue only while a run is active", () => {
  assert.equal(resolveDelivery("send", false), "send");
  assert.equal(resolveDelivery("send", true), "queue");
  assert.equal(resolveDelivery("queue", true), "queue");
  assert.equal(resolveDelivery("steer", true), "steer");
  assert.equal(resolveDelivery("queue", false), "queue");
  assert.equal(resolveDelivery("steer", false), "steer");
});

test("an accepted queued reply is a follow-up success, not an empty answer", () => {
  const result = classifyChatReply(
    {
      ok: true,
      reply: {
        conversation: "chat-1",
        reply: "",
        engine: "opencode",
        queued: true,
        delivery: "queue",
        queue_item: "qmsg_1",
      },
    },
    "queue",
  );
  assert.equal(result.accepted, true);
  assert.equal(result.followUp, true);
  assert.equal(result.queued, true);
  assert.equal(result.queueItem, "qmsg_1");
  assert.equal(result.requiresAnswer, false);
  assert.equal(result.preserveActiveRun, true);
  assert.equal(result.answer, "");
});

test("the chat request always carries its typed delivery", () => {
  assert.match(
    actionsSource,
    /conversation:\s*conversationId,\s*delivery,\s*\.\.\.\(runId\s*\?\s*\{ run_id: runId \}/,
  );
});

test("chat_started and chat_done move only the matching active run", () => {
  const target = {
    cur: "chat-1",
    run: 0,
    runId: "",
    streamText: "old answer",
    activeEngine: "",
  };

  assert.equal(
    applyChatStarted(target, {
      run_id: "run-2",
      conversation_id: "chat-1",
      engine: "rig",
    }),
    true,
  );
  assert.equal(target.run, 1);
  assert.equal(target.runId, "run-2");
  assert.equal(target.activeEngine, "rig");
  assert.equal(target.streamText, "");

  assert.equal(
    applyChatStarted(target, {
      run_id: "run-3",
      conversation_id: "another-chat",
      engine: "opencode",
    }),
    false,
  );
  assert.equal(target.runId, "run-2");

  assert.equal(applyChatDone(target, { run_id: "run-old" }), false);
  assert.equal(target.run, 1);
  assert.equal(target.runId, "run-2");

  assert.equal(applyChatDone(target, { run_id: "run-2" }), true);
  assert.equal(target.run, 0);
  assert.equal(target.runId, "");
  assert.equal(target.activeEngine, "");
  assert.equal(target.streamText, "");
});

test("queue events request a refresh only for the open conversation", () => {
  for (const type of [
    "queued",
    "admitted",
    "admission_unknown",
    "queued_done",
    "queue_changed",
  ]) {
    assert.deepEqual(
      queueRefreshTrigger({ type, conversation_id: "chat-1" }, "chat-1"),
      { refresh: true, conversation: "chat-1", type },
    );
  }

  assert.equal(
    queueRefreshTrigger({ type: "queued", conversation_id: "chat-2" }, "chat-1")
      .refresh,
    false,
  );
  assert.equal(
    queueRefreshTrigger({ type: "chat_done", conversation_id: "chat-1" }, "chat-1")
      .refresh,
    false,
  );
});

test("a queue read is reused only within the same conversation generation", () => {
  const active = { conversation: "chat-1", generation: 4 };
  assert.equal(followUpReadCanReuse(active, "chat-1", 4), true);
  assert.equal(followUpReadCanReuse(active, "chat-1", 5), false);
  assert.equal(followUpReadCanReuse(active, "chat-2", 4), false);
  assert.match(
    loaderSource,
    /followUpReadCanReuse\(followUpFetch, requested, generation\)/,
  );
});

test("remove and retry use the local durable queue routes", () => {
  assert.equal(
    followUpItemPath("chat/one", "qmsg/a", "remove"),
    "/api/sessions/chat%2Fone/queue/qmsg%2Fa",
  );
  assert.equal(
    followUpItemPath("chat/one", "qmsg/a", "retry"),
    "/api/sessions/chat%2Fone/queue/qmsg%2Fa/retry",
  );
  assert.match(
    actionsSource,
    /followUpItemPath\(conversation, id, "remove"\)\s*,\s*\{ method: "DELETE" \}/,
  );
  assert.match(
    actionsSource,
    /followUpItemPath\(conversation, id, "retry"\)\s*,\s*\{ method: "POST" \}/,
  );
});

test("a failed queue item shows its reason and a retry control", () => {
  const html = followUpRailHtml([
    {
      id: "qmsg_1",
      conversation_id: "chat-1",
      text: "Try this again",
      delivery: "queue",
      status: "failed",
      reason: "The engine refused the prompt.",
    },
  ]);
  assert.match(html, /The engine refused the prompt\./);
  assert.match(html, /data-a="qretry" data-v="qmsg_1"/);
  assert.match(html, />Retry<\/button>/);
  assert.match(html, /data-a="qremove" data-v="qmsg_1"/);
});

test("queue text, ids, and failure reasons are escaped", () => {
  const html = followUpRailHtml([
    {
      id: 'q"<&',
      text: '<script>alert("x")</script>',
      reason: '<img src=x onerror="alert(1)">',
      delivery: "queue",
      status: "failed",
    },
  ]);
  const amp = String.fromCharCode(38);
  assert.doesNotMatch(html, /<script>/);
  assert.doesNotMatch(html, /<img\b/);
  assert.ok(html.includes(`${amp}lt;script${amp}gt;`));
  assert.ok(html.includes(`${amp}lt;img src=x onerror=${amp}quot;alert(1)${amp}quot;${amp}gt;`));
  assert.ok(html.includes(`data-qid="q${amp}quot;${amp}lt;${amp}amp;"`));
});
