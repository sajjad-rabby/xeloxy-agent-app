import assert from "node:assert/strict";
import test from "node:test";
import { state } from "../../crates/xeloxy-ui/src/assets/modules/state.js";
import { readFile } from "node:fs/promises";
import { autos } from "../../crates/xeloxy-ui/src/assets/modules/views/automations.js";
import { boardView } from "../../crates/xeloxy-ui/src/assets/modules/views/board.js";
import { listMenu } from "../../crates/xeloxy-ui/src/assets/modules/components/menus.js";
import { skills } from "../../crates/xeloxy-ui/src/assets/modules/views/skills.js";
import { tools } from "../../crates/xeloxy-ui/src/assets/modules/views/tools.js";
import { side } from "../../crates/xeloxy-ui/src/assets/modules/views/shell.js";

test("sidebar keeps nav items in a dedicated nav region", () => {
  state.view = "auto";
  const html = side();
  assert.match(html, /<nav class="sd-nav" aria-label="Main">/);
  assert.match(html, /data-v="dash"/);
  assert.match(html, /data-v="tools"/);
  assert.doesNotMatch(html, /sd-nav[\s\S]*data-v="new"/);
});

test("empty automations show sample preview without writing selectors for fake runs", () => {
  state.autos = [];
  state.autoSel = 0;
  const html = autos();
  assert.match(html, /Sample preview/);
  assert.match(html, /Morning standup summary/);
  assert.match(html, /data-a="aadd"/);
  assert.doesNotMatch(html, /data-a="arun"/);
  assert.doesNotMatch(html, /data-a="aon"/);
});

test("real automations keep the smoke list selector shape", () => {
  state.autos = [
    {
      id: 9,
      n: 'Smoke <b>auto',
      type: "daily",
      time: "09:00",
      ws: "w1",
      on: 1,
      runs: [{ t: "today", s: "Succeeded" }],
      p: "hello",
      nf: 1,
    },
  ];
  state.autoSel = 0;
  state.ws = [{ key: "w1", n: "Workspace" }];
  const html = autos();
  assert.match(html, /class="cd pad row auto-row"/);
  assert.match(html, /Smoke &lt;b&gt;auto/);
  assert.match(html, /data-a="arun" data-v="9"/);
  assert.doesNotMatch(html, /Sample preview/);
});

test("empty board uses demo cards that are not real .bc targets", () => {
  state.bq = "";
  state.board = [
    { id: "a", n: "Backlog", cards: [] },
    { id: "b", n: "In progress", cards: [] },
    { id: "c", n: "Review", cards: [] },
    { id: "d", n: "Done", cards: [] },
  ];
  const html = boardView();
  assert.match(html, /Sample preview/);
  assert.match(html, /class="bc-demo"/);
  assert.doesNotMatch(html, /class="bc"/);
  assert.match(html, /id="nca"/);
  assert.match(html, /data-a="cadd"/);
});

test("skills redesign escapes dynamic copy and supports sample empty state", () => {
  state.skills = [];
  state.skF = "All";
  state.skq = "";
  state.skView = "grid";
  const empty = skills();
  assert.match(empty, /Sample preview/);
  assert.match(empty, /release-checklist/);

  const evil = '"><img src=x>';
  state.skills = [{ id: "1", n: evil, d: evil, src: evil, scope: evil, on: 1, used: 2, needsReview: false }];
  const html = skills();
  assert.doesNotMatch(html, /<img/);
  assert.match(html, /&lt;img src=x&gt;/);
  assert.doesNotMatch(html, /Sample preview/);
});

test("empty tools page shows sample MCP cards without detail actions", () => {
  state.mcp = [];
  state.mcpFilter = "";
  state.toolsSub = "mcp";
  state.mcpSel = 0;
  const html = tools();
  assert.match(html, /Sample preview/);
  assert.match(html, /filesystem/);
  assert.match(html, /data-a="mcpa"/);
  assert.doesNotMatch(html, /data-a="mcpd"/);
});

test("add MCP modal keeps smoke fields and avoids float overlap", async () => {
  const { mcpModal } = await import("../../crates/xeloxy-ui/src/assets/modules/views/tools.js");
  state.mcpType = "remote";
  state.mcpDraft = { name: '"><img src=x>', url: "https://example.com/mcp" };
  state.mcpOAuth = 1;
  state.mcpOAuthDraft = { clientId: "id", clientSecret: "secret", scope: "read" };
  const html = mcpModal();
  assert.match(html, /class="md mcp-md"/);
  assert.match(html, /id="mn"/);
  assert.match(html, /id="mu"/);
  assert.match(html, /id="mci"/);
  assert.match(html, /mcp-md-foot/);
  assert.match(html, /data-a="mctest"/);
  assert.match(html, /data-a="ms"/);
  assert.doesNotMatch(html, /float:right|<img/);
  assert.match(html, /&lt;img src=x&gt;/);
});

test("create workspace modal opens on folder pick without a one-option type step", async () => {
  const { wsModal } = await import("../../crates/xeloxy-ui/src/assets/modules/views/modals.js");
  state.folder = "";
  const empty = wsModal();
  assert.match(empty, /class="md ws-md"/);
  assert.match(empty, /data-a="wpick"/);
  assert.match(empty, /Choose folder/);
  assert.match(empty, /data-a="wcreate"[^>]*disabled/);
  assert.doesNotMatch(empty, /data-a="wnext"/);
  state.folder = 'D:\\lead_sa\\"><img src=x>';
  const ready = wsModal();
  assert.match(ready, /Change folder/);
  assert.match(ready, /&lt;img src=x&gt;/);
  assert.doesNotMatch(ready, /<img src=x>/);
  assert.match(ready, /data-a="wcreate" aria-disabled="false"/);
  assert.doesNotMatch(ready, /data-a="wcreate"[^>]*\sdisabled(?:\s|=|>)/);
});

test("board list menu shows rename, add card and delete without clearing-to-delete", async () => {
  state.pop = { t: "list", id: "backlog", x: 200, y: 120 };
  const menu = listMenu();
  assert.match(menu, /role="menu"/);
  assert.match(menu, /data-a="lrename"/);
  assert.match(menu, /data-a="ladd"/);
  assert.match(menu, /data-a="ldel"/);
  const actionsSource = await readFile(
    new URL("../../crates/xeloxy-ui/src/assets/modules/actions.js", import.meta.url),
    "utf8",
  );
  assert.match(actionsSource, /t: "list"/);
  assert.match(actionsSource, /lrename\(\)/);
  assert.match(actionsSource, /ldel\(\)/);
  assert.doesNotMatch(actionsSource, /Clear the name to delete the list/);
});

test("voice panel has stage, status, three tabs and escapes approval text", async () => {
  const { avatarPanel } = await import("../../crates/xeloxy-ui/src/assets/modules/components/avatar-panel.js");
  state.msgs = [];
  state.run = 0;
  state.approvals = [];
  state.avTab = "activity";
  const idle = avatarPanel(true);
  assert.match(idle, /class="av-stage">\s*<div class="av-ring">\s*<canvas id="av"/);
  assert.match(idle, /class="av-companion"/);
  assert.match(idle, /Connected/);
  for (const tab of ["activity", "approvals", "identity"]) {
    assert.match(idle, new RegExp(`data-a="avtab" data-v="${tab}"`));
  }
  assert.match(idle, /No activity yet/);
  assert.match(idle, /data-a="avt" aria-label="Open voice panel"/);
  assert.doesNotMatch(idle, /class="bar"|ft-state/);
  assert.match(idle, /class="av-laptop"/);
  assert.match(idle, /class="av-opt" data-a="avmenu"/);
  assert.doesNotMatch(idle, /class="ft"|id="avm"|data-a="avsend"/);
  assert.match(idle, /class="av-paw-l"/);
  assert.match(idle, /class="av-paw-r"/);
  assert.match(idle, /class="av-arm-l"/);

  const { avatarMenu } = await import("../../crates/xeloxy-ui/src/assets/modules/components/menus.js");
  state.pop = { t: "avmenu", x: 1200, y: 200 };
  const menu = avatarMenu();
  for (const value of ["change", "speakout", "cam", "min", "settings", "hide"]) {
    assert.match(menu, new RegExp(`data-a="avm" data-v="${value}"`));
  }
  const { avatarModal } = await import("../../crates/xeloxy-ui/src/assets/modules/components/avatar-panel.js");
  const picker = avatarModal();
  assert.match(picker, /Change avatar/);
  assert.match(picker, /data-a="avstyle" data-v="companion"/);
  assert.match(picker, /data-a="avstyle" data-v="hologram"/);
  assert.match(picker, /data-a="avpick"/);
  assert.doesNotMatch(picker, /id="av-file"/);
  const appSource = await readFile(new URL("../../crates/xeloxy-ui/src/assets/app.js", import.meta.url), "utf8");
  assert.match(appSource, /document\.body\.appendChild\(input\)/);
  assert.match(appSource, /if \(name === "avpick"\)/);
  const actionSource = await readFile(new URL("../../crates/xeloxy-ui/src/assets/modules/actions.js", import.meta.url), "utf8");
  assert.match(actionSource, /document\.body\.appendChild\(input\)/);
  assert.match(picker, /data-a="avdone"/);
  state.avImage = "data:image/webp;base64,AAAA";
  assert.match(avatarModal(), /data-a="avstyle" data-v="custom"/);
  state.avImage = "";
  const { callControls } = await import("../../crates/xeloxy-ui/src/assets/modules/components/avatar-panel.js");
  state.callActive = false;
  assert.match(callControls(), /class="hd-call"[\s\S]*data-a="call"/);
  state.callActive = true;
  const liveCall = callControls();
  assert.match(liveCall, /On call/);
  assert.match(liveCall, /data-a="callend"/);
  const { callStage } = await import("../../crates/xeloxy-ui/src/assets/modules/components/avatar-panel.js");
  const stage = callStage();
  assert.match(stage, /class="call-stage/);
  assert.match(stage, /data-a="callspeaker"/);
  assert.match(stage, /data-a="callmute"/);
  assert.match(stage, /data-a="callend"/);
  assert.match(stage, /Listening/);
  const callAudio = await readFile(new URL("../../crates/xeloxy-ui/src/assets/modules/call-audio.js", import.meta.url), "utf8");
  assert.match(callAudio, /onaudioprocess/);
  assert.match(callAudio, /silenceMs >= 1100/);
  const callActions = await readFile(new URL("../../crates/xeloxy-ui/src/assets/modules/actions.js", import.meta.url), "utf8");
  assert.match(callActions, /if \(spoken \|\| state\.callActive\) await speakText\(result\.answer\)/);
  assert.match(callActions, /await actions\.send\(\)/);
  const stt = await readFile(new URL("../../crates/xeloxy-voice/src/stt.rs", import.meta.url), "utf8");
  assert.match(stt, /\.arg\("auto"\)/);
  state.callActive = false;
  state.avStyle = "custom";
  state.avImage = "data:image/webp;base64,AAAA";
  const custom = avatarPanel(true);
  assert.match(custom, /class="av-custom-img"/);
  assert.match(custom, /av-mode-custom/);
  assert.match(custom, /<canvas id="av" hidden>/);

  state.avStyle = "hologram";
  const hologram = avatarPanel(true);
  assert.match(hologram, /av-mode-hologram/);
  assert.match(hologram, /<canvas id="av"><\/canvas>/);
  assert.doesNotMatch(hologram, /class="av-companion"/);
  assert.doesNotMatch(hologram, /class="av-custom-img"/);

  state.avStyle = "companion";
  state.avImage = "";
  const companion = avatarPanel(true) + picker;
  const ids = [...companion.matchAll(/\sid="(av-(?:body|visor|band|cheek)-[^"]+)"/g)].map((match) => match[1]);
  assert.equal(new Set(ids).size, ids.length);

  const css = await readFile(new URL("../../crates/xeloxy-ui/src/assets/styles.css", import.meta.url), "utf8");
  assert.match(css, /\.av-mode-companion \.av-ring > canvas/);
  assert.match(css, /\.av-ring canvas\[hidden\]/);
  const renderSource = await readFile(new URL("../../crates/xeloxy-ui/src/assets/modules/render.js", import.meta.url), "utf8");
  assert.match(renderSource, /oldCanvas\.hidden = newCanvas\.hidden/);

  state.callActive = true;
  state.callStartedAt = Date.now();
  const onCall = avatarPanel(true);
  assert.match(onCall, /class="av [^"]*on-call/);
  assert.doesNotMatch(onCall, /class="ft"/);
  assert.match(onCall, /On call/);
  assert.match(callControls(), /data-a="callend"/);
  state.callActive = false;
  state.callStartedAt = 0;
  state.pop = null;
  state.avDraft = '"><img src=x>';
  assert.doesNotMatch(avatarPanel(true), /<img/);
  state.avDraft = "";
  assert.doesNotMatch(idle, /class="av [^"]*working/);

  state.run = 1;
  state.streamText = "";
  const warming = avatarPanel(true);
  assert.match(warming, /class="av [^"]*working/);
  assert.match(warming, /Warming up/);
  state.streamText = "Reading the file";
  assert.match(avatarPanel(true), />Working</);
  state.run = 0;
  state.streamText = "";

  const now = Date.now();
  state.avFold = {};
  state.cur = "c1";
  state.ws = [{ key: "w", n: "Deen <b>", chats: [
    { id: "c1", t: "Write video script", updatedAt: now },
    { id: "c2", t: '"><img src=x>', updatedAt: now - 3 * 86400000 },
  ] }];
  const list = avatarPanel(true);
  assert.match(list, /data-a="avfold" data-v="Today"/);
  assert.match(list, /data-a="chat" data-v="c1"/);
  assert.match(list, /Deen &lt;b&gt;/);
  assert.doesNotMatch(list, /<img|<b>"/);
  state.run = 1;
  state.streamText = "Reviewing video topics";
  const busy = avatarPanel(true);
  assert.match(busy, /class="av-task live"/);
  assert.match(busy, /Working on Write video script/);
  state.avFold = { Today: true };
  assert.doesNotMatch(avatarPanel(true), /data-v="c1"/);
  state.run = 0;
  state.streamText = "";
  state.avFold = {};
  state.ws = [];
  state.cur = null;

  state.avTab = "approvals";
  state.approvals = [{ id: "a1", summary: '"><img src=x>', detail: "shell" }];
  const asking = avatarPanel(true);
  assert.match(asking, /class="av-badge">1</);
  assert.match(asking, /data-a="appr" data-v="a1" data-answer="once"/);
  assert.match(asking, /&lt;img src=x&gt;/);
  assert.doesNotMatch(asking, /<img/);
  state.approvals = [];
  state.avTab = "activity";
});

test("settings hub and pages use set-wrap cards without overlapping inline stacks", async () => {
  const { settings } = await import("../../crates/xeloxy-ui/src/assets/modules/views/settings.js");
  state.sub = "home";
  state.t = state.t || {};
  state.folders = state.folders || [];
  state.grants = state.grants || [];
  state.prov = state.prov || [];
  state.oll = state.oll || [];
  state.ollState = state.ollState || { loaded: false };
  state.models = state.models || [];
  state.shortcuts = state.shortcuts || {};
  state.engines = state.engines || { opencode: {}, rig: {} };
  state.vprov = state.vprov || [];
  state.kiriSt = "missing";
  state.slack = state.slack || {};
  state.migSources = state.migSources || { all: [], detected: [], support: [] };

  const hub = settings();
  assert.match(hub, /class="set"/);
  assert.match(hub, /class="set-wrap"/);
  assert.match(hub, /class="set-hub-card"/);
  assert.match(hub, /data-a="sub" data-v="prefs"/);
  assert.match(hub, /aria-current="page"|data-a="nav" data-v="new"/);

  for (const sub of [
    "prefs",
    "perms",
    "adv",
    "providers",
    "ollama",
    "voice",
    "skills",
    "migration",
    "integrations",
    "appearance",
    "keys",
    "updates",
    "account",
  ]) {
    state.sub = sub;
    const html = settings();
    assert.match(html, /class="set-wrap"/);
    assert.match(html, /class="set-head"/);
    assert.match(html, /class="set-card"|class="set-section"/);
    assert.match(html, new RegExp(`data-v="${sub}"[^>]*aria-current="page"|aria-current="page"[^>]*data-v="${sub}"`));
  }
});
