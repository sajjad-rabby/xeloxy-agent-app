#!/usr/bin/env node
// XELOXY UI smoke test.
//
// It drives the live desktop shell (Tauri WebView2) over the Chrome
// DevTools Protocol and checks the things that break silently: a JavaScript
// error stops the whole module, a wrong element id makes a render a no-op,
// and a control that was renamed still looks fine in the source.
//
// Usage:
//   node tools/ui-smoke/smoke.js [--port 9222] [--target http://127.0.0.1:PORT/]
//
// The desktop shell must be running with the remote debugging port open:
//
//   $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222"
//   $env:XELOXY_HOME = "E:\XELOXY-Rust\profile-smoke"
//   & "target\debug\xeloxy-desktop.exe"
//
// The script exits 0 when every check passes and 1 when one fails, so it
// can be run before every UI commit.

const fs = require("fs");
const os = require("os");
const path = require("path");

const args = process.argv.slice(2);
const argValue = (name, fallback) => {
  const index = args.indexOf(name);
  return index >= 0 && args[index + 1] ? args[index + 1] : fallback;
};

const CDP_PORT = argValue("--port", process.env.XELOXY_CDP_PORT || "9222");
const CDP_LIST = `http://127.0.0.1:${CDP_PORT}/json`;
const SHOT_DIR = argValue("--shots", "");

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/* ------------------------------------------------------------------ */
/* The checks                                                         */
/* ------------------------------------------------------------------ */

const checks = [];
function check(name, ok, detail) {
  checks.push({ name, ok: !!ok, detail: detail ?? "" });
  const mark = ok ? "PASS" : "FAIL";
  console.log(`  [${mark}] ${name}${detail ? ` — ${detail}` : ""}`);
  return !!ok;
}

async function findPage() {
  const res = await fetch(CDP_LIST);
  const targets = await res.json();
  const page = targets.find(
    (t) => t.type === "page" && t.url.startsWith("http://127.0.0.1:"),
  );
  if (!page) throw new Error("no XELOXY page target on the debugging port");
  return page;
}

/* The local profile gate is a lock screen: the app behind it is there, but
   a person cannot use it until they sign in. A reload brings the lock
   screen back, so the test signs in again after every reload. Without
   this, the checks after a reload would run against an app that never
   finished booting. */
async function signInIfNeeded(cdp) {
  const gateUp = await cdp.eval(`!document.querySelector('#gate')?.hidden`);
  if (!gateUp) return false;
  const password = process.env.XELOXY_SMOKE_PASSWORD || "";
  if (!password) {
    console.log(
      "  [WARN] the profile gate is up and XELOXY_SMOKE_PASSWORD is not set; " +
        "the checks run behind the gate",
    );
    return false;
  }
  await cdp.eval(`(() => {
    const field = document.querySelector('#gate-signin-password');
    field.value = ${JSON.stringify(password)};
    field.dispatchEvent(new Event('input', {bubbles:true}));
    document.querySelector('#gate-submit').click();
    return true;
  })()`);
  await sleep(1500);
  return true;
}

class Cdp {
  constructor(ws) {
    this.ws = ws;
    this.id = 0;
    this.pending = new Map();
    this.events = [];
    ws.addEventListener("message", (event) => {
      const message = JSON.parse(event.data);
      if (message.id && this.pending.has(message.id)) {
        const { resolve, reject } = this.pending.get(message.id);
        this.pending.delete(message.id);
        if (message.error) reject(new Error(JSON.stringify(message.error)));
        else resolve(message.result);
      } else if (message.method) {
        this.events.push(message);
      }
    });
  }

  send(method, params = {}) {
    const id = ++this.id;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify({ id, method, params }));
      setTimeout(() => {
        if (this.pending.has(id)) {
          this.pending.delete(id);
          reject(new Error(`timeout: ${method}`));
        }
      }, 120000);
    });
  }

  async eval(expression) {
    const result = await this.send("Runtime.evaluate", {
      expression,
      returnByValue: true,
      awaitPromise: true,
    });
    if (result.exceptionDetails) {
      throw new Error(
        `eval threw: ${JSON.stringify(
          result.exceptionDetails.exception?.description || result.exceptionDetails.text,
        )}`,
      );
    }
    return result.result.value;
  }
}

/* ------------------------------------------------------------------ */

(async () => {
  const page = await findPage();
  console.log(`XELOXY UI smoke test`);
  console.log(`target: ${page.url}`);

  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    ws.addEventListener("open", resolve);
    ws.addEventListener("error", reject);
  });
  const cdp = new Cdp(ws);
  await cdp.send("Runtime.enable");
  await cdp.send("Log.enable");
  await cdp.send("Page.enable");

  /* The conversation screen has no nav item of its own: it is reached by
     opening a conversation in the rail, the way a person reaches it. */
  const openAConversation = async () => {
    await cdp.eval(`(() => {
      document.querySelectorAll('#rail-projects .workspace-toggle').forEach((a) => {
        if (a.getAttribute('aria-expanded') === 'false') a.click();
      });
      const row = document.querySelector('#rail-projects .workspace-session .session-link')
        || document.querySelector('#rail-pinned .session-link');
      if (row) row.click();
      return !!row;
    })()`);
    await sleep(1200);
  };

  /* Enabling the log domain replays the entries the page already holds,
     so a failure from an earlier session would be judged as if it had
     happened during this run. The entries are cleared first, so the
     console check is about this run and nothing else. */
  await cdp.send("Log.clear");

  /* Reload so the load-time output is captured too. */
  await cdp.send("Page.reload", { ignoreCache: true });
  await sleep(9000);

  /* The window keeps the size it was left at, so the layout checks would
     otherwise depend on whatever size the app happened to be opened in. A
     narrow window collapses the sidebar and the avatar panel, which is
     correct behaviour but tells the checks nothing about the layout. The
     viewport is set to the size the app opens at by default, so the
     checks measure the layout and not the window. */
  await cdp.send("Emulation.setDeviceMetricsOverride", {
    width: 1280,
    height: 820,
    deviceScaleFactor: 1,
    mobile: false,
  });
  await sleep(800);

  /* The local profile gate is a lock screen: the app behind it is there,
     but a person cannot use it until they sign in. The smoke test signs
     in the same way, so the checks run against the app as it is used. */
  await signInIfNeeded(cdp);

  /* The stage is remembered between runs, so an earlier run may have left
     it minimized. The room is put back the way it is normally used before
     anything is measured, and the wait is for the app to finish booting,
     because the boot is what restores the stage. */
  await cdp.eval(`(async () => {
    for (let i = 0; i < 60; i++) {
      const dashboard = document.querySelector('#view-dashboard');
      if (dashboard && !dashboard.hidden) break;
      await new Promise(r => setTimeout(r, 250));
    }
    const app = document.querySelector('#app');
    if (app.classList.contains('avatar-collapsed')) {
      document.querySelector('#avatar-panel-toggle').click();
    }
    return true;
  })()`);
  await sleep(1200);

  /* The conversations that are already in the rail are the person's. They
     are remembered so that the run can take away only the ones it made. */
  const sessionsBefore = new Set(
    JSON.parse(
      await cdp.eval(
        `fetch('/api/sessions').then(r => r.json()).then(d => JSON.stringify((d.sessions || []).map(s => s.id)))`,
      ),
    ),
  );

  const consoleErrors = cdp.events
    .filter(
      (e) =>
        e.method === "Runtime.consoleAPICalled" &&
        (e.params.type === "error" || e.params.type === "warning"),
    )
    .map(
      (e) =>
        `${e.params.type}: ` +
        e.params.args.map((a) => a.value ?? a.description ?? a.type).join(" "),
    );
  const exceptions = cdp.events
    .filter((e) => e.method === "Runtime.exceptionThrown")
    .map(
      (e) =>
        "exception: " +
        (e.params.exceptionDetails.exception?.description ||
          e.params.exceptionDetails.text),
    );
  const logErrors = cdp.events
    .filter((e) => e.method === "Log.entryAdded" && e.params.entry.level === "error")
    .map((e) => `log: ${e.params.entry.text} @ ${e.params.entry.url || "?"}`);

  console.log("\n== console ==");
  check(
    "no console errors, exceptions or log errors",
    consoleErrors.length === 0 && exceptions.length === 0 && logErrors.length === 0,
    [...consoleErrors, ...exceptions, ...logErrors].join(" | "),
  );

  console.log("\n== every view renders ==");
  for (const view of [
    "dashboard",
    "chat",
    "board",
    "automations",
    "mcp",
    "settings",
  ]) {
    /* Settings is reached from the profile footer, the way OpenWork does
       it, so it has no nav item of its own. The conversation screen is
       reached by opening a conversation, so the rail is opened first. */
    const click =
      view === "settings"
        ? `document.querySelector('#profile-button').click()`
        : view === "chat"
          ? `(() => {
              document.querySelectorAll('#rail-projects .workspace-toggle').forEach((a) => {
                if (a.getAttribute('aria-expanded') === 'false') a.click();
              });
              const row = document.querySelector('#rail-projects .workspace-session .session-link')
                || document.querySelector('#rail-pinned .session-link');
              if (row) row.click();
              return !!row;
            })()`
          : `document.querySelector('[data-view="${view}"]').click()`;
    await cdp.eval(click);
    await sleep(2200);
    const result = JSON.parse(
      await cdp.eval(`(() => {
        const active = [...document.querySelectorAll('.view')].filter(x => !x.hidden).map(x => x.id);
        /* Each screen keeps its content in its own element: the screen
           block for the pages, the transcript and the composer for the
           session, the layout for the MCP screen. */
        const body = document.querySelector('#view-${view} .screen')
          || document.querySelector('#view-${view} .mcp-layout')
          || document.querySelector('#view-${view} .transcript')
          || document.querySelector('#view-${view}');
        const text = body ? body.innerText.trim() : '';
        /* The session view is the transcript plus the composer, so an empty
           conversation still has something on screen. */
        const extra =
          "${view}" === "chat"
            ? (document.querySelector('.composer')?.innerText || "").trim()
            : "";
        const total = text.length + extra.length;
        return JSON.stringify({
          ok: active.length === 1 && active[0] === 'view-${view}',
          chars: total,
          head: (text + " " + extra).replace(/\\s+/g, ' ').slice(0, 70),
        });
      })()`),
    );
    check(
      `the ${view} view shows one screen with real content`,
      result.ok && (result.chars > 40 || view === "chat"),
      `${result.chars} chars — ${result.head}`,
    );
  }

  console.log("\n== the file explorer ==");
  /* The explorer only walks folders the person bound, so the test binds one
     of its own, uses it, and takes it away again at the end. The folder is
     a throwaway one under the system temp directory. */
  const explorerFolder = path.join(os.tmpdir(), `xeloxy-smoke-explorer-${Date.now()}`);
  fs.mkdirSync(explorerFolder, { recursive: true });
  fs.writeFileSync(path.join(explorerFolder, "smoke-note.txt"), "SMOKE FILE OK\n");
  const workspacesBefore = JSON.parse(
    await cdp.eval(`fetch('/api/settings').then(r => r.json()).then(d => JSON.stringify((d.settings?.workspaces || []).map(w => w.id)))`),
  );
  const added = JSON.parse(
    await cdp.eval(
      `fetch('/api/settings/workspaces', {method:'POST', headers:{'Content-Type':'application/json'}, body: JSON.stringify({name:'Smoke explorer', folder:${JSON.stringify(explorerFolder)}})})` +
        `.then(r => r.json()).then(d => JSON.stringify(d))`,
    ),
  );
  check(
    "a workspace can be bound to a folder",
    added.ok === true && !!added.workspace?.id,
    JSON.stringify(added).slice(0, 160),
  );

  /* The explorer is reached from the workspace's own menu, the way the
     reference does it: the workspace row carries the menu, and the menu
     carries "Open files". */
  await cdp.eval(`(async () => {
    for (let i = 0; i < 40; i++) {
      const rows = [...document.querySelectorAll('#rail-projects .workspace-row')];
      const row = rows.find(r => (r.querySelector('.label')?.title || '') === ${JSON.stringify(explorerFolder)});
      if (row) {
        row.querySelector('.workspace-more')?.click();
        return true;
      }
      await new Promise(r => setTimeout(r, 250));
    }
    return false;
  })()`);
  await sleep(700);
  const opened = await cdp.eval(
    `(() => { const b = [...document.querySelectorAll('.session-menu .session-menu-item')].find(x => x.textContent.trim() === 'Open files'); if (!b) return 'no menu item'; b.click(); return 'clicked'; })()`,
  );
  await sleep(1800);
  const tree = JSON.parse(
    await cdp.eval(`JSON.stringify({
      hasTree: !!document.querySelector('#file-tree'),
      names: [...document.querySelectorAll('#file-tree .tree-file-btn')].map(b => b.textContent.trim()),
      hasViewer: !!document.querySelector('#file-viewer'),
      view: [...document.querySelectorAll('.view')].filter(x => !x.hidden).map(x => x.id),
    })`),
  );
  check(
    "the explorer shows the files in a bound folder",
    opened === "clicked" &&
      tree.hasTree &&
      tree.names.includes("smoke-note.txt") &&
      tree.view.includes("view-files"),
    `${opened} — ${tree.names.join(", ")}`,
  );

  await cdp.eval(
    `(() => { const b = [...document.querySelectorAll('#file-tree .tree-file-btn')].find(x => x.textContent.trim() === 'smoke-note.txt'); if (!b) return 'no file'; b.click(); return 'clicked'; })()`,
  );
  await sleep(1500);
  const viewed = JSON.parse(
    await cdp.eval(`JSON.stringify({
      body: document.querySelector('#file-viewer .file-body')?.textContent || '',
      head: document.querySelector('#file-viewer .file-head strong')?.textContent || '',
    })`),
  );
  check(
    "a file in the explorer opens and shows its contents",
    viewed.body.includes("SMOKE FILE OK") && viewed.head.includes("smoke-note.txt"),
    `${viewed.head} — ${viewed.body.slice(0, 60)}`,
  );

  await cdp.eval(`document.querySelector('#workspace-back')?.click()`);
  await sleep(1500);
  const backFromFiles = JSON.parse(
    await cdp.eval(`JSON.stringify({
      /* The button stays in the page; what matters is that it is not on
         screen any more, because the files screen is closed. */
      backVisible: (() => { const b = document.querySelector('#workspace-back'); return !!b && b.getBoundingClientRect().height > 0; })(),
      view: [...document.querySelectorAll('.view')].filter(x => !x.hidden).map(x => x.id),
    })`),
  );
  check(
    "the explorer goes back to the screen it was opened from",
    !backFromFiles.backVisible && !backFromFiles.view.includes("view-files"),
    backFromFiles.view.join(", "),
  );

  console.log("\n== the workspaces in the rail ==");
  /* A conversation belongs to the workspace it was made in, so the rail
     carries the button that starts one and the menu that acts on the
     workspace itself. */
  const beforeNew = JSON.parse(
    await cdp.eval(`fetch('/api/sessions').then(r => r.json()).then(d => JSON.stringify({
      count: (d.sessions || []).length,
    }))`),
  );
  await cdp.eval(`document.querySelector('#rail-new-chat')?.click()`);
  await sleep(1800);
  const newSession = JSON.parse(
    await cdp.eval(`JSON.stringify({
      newScreen: !!document.querySelector('#view-new') && !document.querySelector('#view-new').hidden,
      chat: !!document.querySelector('#view-chat') && !document.querySelector('#view-chat').hidden,
      dialog: !document.querySelector('#modal-backdrop')?.hidden,
      valueDialog: !document.querySelector('#value-backdrop')?.hidden,
      setup: document.querySelector('#new-setup-label')?.textContent.trim() || '',
      workspace: document.querySelector('#new-workspace-label')?.textContent.trim() || '',
      focused: document.activeElement?.id || '',
    })`),
  );
  check(
    "a new session opens the new-session screen, with no dialog in the way",
    newSession.newScreen && !newSession.chat && !newSession.dialog && !newSession.valueDialog,
    `new=${newSession.newScreen} chat=${newSession.chat} dialog=${newSession.dialog} valueDialog=${newSession.valueDialog}`,
  );
  check(
    "the new-session screen carries one choice for the model and one for the workspace",
    newSession.setup.length > 0 && newSession.workspace.length > 0,
    `model="${newSession.setup}" workspace="${newSession.workspace}"`,
  );

  const afterNew = JSON.parse(
    await cdp.eval(`fetch('/api/sessions').then(r => r.json()).then(d => JSON.stringify({
      count: (d.sessions || []).length,
    }))`),
  );
  check(
    "the new-session screen does not create a conversation until a prompt is sent",
    afterNew.count === beforeNew.count,
    `${beforeNew.count} before, ${afterNew.count} after`,
  );

  const railWorkspace = JSON.parse(
    await cdp.eval(`JSON.stringify({
      rows: document.querySelectorAll('#rail-projects .workspace-row').length,
      add: document.querySelectorAll('#rail-projects .workspace-add').length,
      more: document.querySelectorAll('#rail-projects .workspace-more').length,
    })`),
  );
  check(
    "every workspace in the rail carries a new-session button and a menu",
    railWorkspace.rows === railWorkspace.add && railWorkspace.rows === railWorkspace.more && railWorkspace.rows >= 1,
    `${railWorkspace.rows} row(s), ${railWorkspace.add} add, ${railWorkspace.more} menu`,
  );

  await cdp.eval(`document.querySelector('#rail-projects .workspace-more')?.click()`);
  await sleep(600);
  const workspaceMenu = JSON.parse(
    await cdp.eval(`JSON.stringify({
      open: !!document.querySelector('.session-menu'),
      items: [...document.querySelectorAll('.session-menu .session-menu-item')].map(b => b.textContent.trim()),
    })`),
  );
  check(
    "the workspace menu opens with the actions it offers",
    workspaceMenu.open &&
      workspaceMenu.items.includes("Rename") &&
      workspaceMenu.items.includes("Open files") &&
      workspaceMenu.items.includes("Remove from list"),
    workspaceMenu.items.join(", "),
  );
  await cdp.eval(`document.dispatchEvent(new KeyboardEvent('keydown', {key:'Escape'}))`);
  await sleep(300);

  /* The plus on a workspace opens the same screen with that workspace
     already chosen. */
  await cdp.eval(`document.querySelector('#rail-projects .workspace-add')?.click()`);
  await sleep(1200);
  const picked = JSON.parse(
    await cdp.eval(`JSON.stringify({
      newScreen: !!document.querySelector('#view-new') && !document.querySelector('#view-new').hidden,
      workspace: document.querySelector('#new-workspace-label')?.textContent.trim() || '',
    })`),
  );
  check(
    "the plus on a workspace opens the new-session screen with that workspace chosen",
    picked.newScreen && picked.workspace.length > 0 && picked.workspace !== "No workspace",
    `the screen says "${picked.workspace}"`,
  );

  /* The one chip opens the model, the effort and the engine together. */
  await cdp.eval(`document.querySelector('#new-setup')?.click()`);
  await sleep(700);
  const setupMenu = JSON.parse(
    await cdp.eval(`JSON.stringify({
      open: !!document.querySelector('.setup-popover'),
      focused: document.activeElement?.id || '',
      models: document.querySelectorAll('.setup-popover .model-row').length,
      effort: document.querySelectorAll('.setup-popover [data-setup-effort]').length,
      engines: document.querySelectorAll('.setup-popover [data-setup-engine]').length,
      workspaces: document.querySelectorAll('.setup-popover [data-setup-workspace]').length,
    })`),
  );
  check(
    "the one chip opens the model, the effort and the engine in one menu",
    setupMenu.open &&
      setupMenu.focused === "setup-search" &&
      setupMenu.models >= 1 &&
      setupMenu.effort >= 1 &&
      setupMenu.engines === 3,
    JSON.stringify(setupMenu),
  );
  check(
    "the workspace is chosen beside the model, not inside the model menu",
    setupMenu.workspaces === 0,
    `${setupMenu.workspaces} workspace choice(s) inside the model menu`,
  );
  await cdp.eval(`document.dispatchEvent(new KeyboardEvent('keydown', {key:'Escape'}))`);
  await sleep(300);

  /* The workspace chip is its own choice, right after the model chip. */
  await cdp.eval(`document.querySelector('#new-workspace')?.click()`);
  await sleep(700);
  const workspaceMenu2 = JSON.parse(
    await cdp.eval(`JSON.stringify({
      open: !!document.querySelector('.workspace-popover'),
      choices: document.querySelectorAll('.workspace-popover [data-setup-workspace]').length,
    })`),
  );
  check(
    "the workspace chip opens its own list of workspaces",
    workspaceMenu2.open && workspaceMenu2.choices >= 1,
    JSON.stringify(workspaceMenu2),
  );
  await cdp.eval(`document.dispatchEvent(new KeyboardEvent('keydown', {key:'Escape'}))`);
  await sleep(300);

  /* A prompt is what starts the conversation. */
  await cdp.eval(`(() => {
    const field = document.querySelector('#new-input');
    field.value = 'The smoke test starts a conversation in this workspace.';
    field.dispatchEvent(new Event('input', {bubbles:true}));
    document.querySelector('#new-form').requestSubmit();
    return true;
  })()`);
  await sleep(2500);
  const started = JSON.parse(
    await cdp.eval(`fetch('/api/sessions').then(r => r.json()).then(d => JSON.stringify({
      latest: (d.sessions || [])[0]?.workspace || '',
      label: document.querySelector('#chat-workspace-label')?.textContent.trim() || '',
    }))`),
  );
  check(
    "a workspace starts a conversation in that folder",
    started.latest.length > 0 && started.label.length > 0,
    `the conversation works in "${started.latest}" and the composer says "${started.label}"`,
  );

  /* The run that the prompt started is still going. The engine holds the
     machine while it answers, so the rest of the run waits for it: a
     screen that is measured while the engine is busy measures a busy
     machine, not the screen. */
  const runStartedAt = Date.now();
  let runFinished = false;
  for (let i = 0; i < 100; i++) {
    await sleep(3000);
    runFinished = await cdp.eval(`(() => {
      const thinking = [...document.querySelectorAll('#chat-log .msg-agent .text')]
        .some(el => el.innerText.trim() === 'Thinking\\u2026');
      const busy = document.querySelector('#chat-send')?.classList.contains('busy');
      return !thinking && !busy;
    })()`);
    if (runFinished) break;
  }
  check(
    "the run that the prompt started finishes",
    runFinished,
    `${Math.round((Date.now() - runStartedAt) / 1000)}s`,
  );

  console.log("\n== the shell ==");
  /* The shell is measured on the session screen, where the composer and
     the avatar panel are on screen. */
  await openAConversation();
  const shell = JSON.parse(
    await cdp.eval(`(() => {
      const sidebar = document.querySelector('.sidebar');
      const topbar = document.querySelector('.topbar');
      const composer = document.querySelector('.composer');
      const right = document.querySelector('.right-panel');
      const box = (el) => el ? { w: Math.round(el.getBoundingClientRect().width), h: Math.round(el.getBoundingClientRect().height) } : null;
      return JSON.stringify({
        sidebar: box(sidebar),
        topbar: box(topbar),
        composer: box(composer),
        composerRadius: composer ? getComputedStyle(composer).borderRadius : '',
        right: box(right),
        avatarCanvas: !!document.querySelector('#avatar-webgl'),
        navItems: [...document.querySelectorAll('.nav-item .nav-label')].map(e => e.textContent.trim()),
        newSession: document.querySelector('#rail-new-chat')?.innerText.trim().split('\\n')[0],
        profile: document.querySelector('#profile-status')?.textContent.trim(),
        projects: [...document.querySelectorAll('#rail-projects .session-link')].map(e => e.innerText.trim()),
        sessions: document.querySelectorAll('#rail-projects .workspace-session .session-link, #rail-pinned .session-link').length,
      });
    })()`),
  );
  check(
    "the shell has a sidebar, a top bar, the composer and the avatar panel",
    shell.sidebar?.w >= 200 &&
      shell.topbar?.h > 30 &&
      shell.composer?.h > 40 &&
      shell.right?.w > 100,
    JSON.stringify(shell),
  );
  check(
    "the composer is a floating rounded card",
    shell.composerRadius.includes("18"),
    `radius=${shell.composerRadius}`,
  );
  check(
    "the avatar has its own panel",
    shell.avatarCanvas,
    `canvas=${shell.avatarCanvas}`,
  );
  check(
    "the navigation carries only the screens that work",
    shell.navItems.length >= 4 &&
      shell.navItems.includes("Dashboard") &&
      shell.navItems.includes("Tools & MCP") &&
      !shell.navItems.includes("Workspaces") &&
      !shell.navItems.includes("Library"),
    shell.navItems.join(", "),
  );
  check(
    "the profile footer says it is local",
    /local/i.test(shell.profile || ""),
    `profile=${shell.profile}`,
  );

  console.log("\n== the settings screens ==");
  await cdp.eval(`document.querySelector('#profile-button').click()`);
  await sleep(2000);
  const tabs = JSON.parse(
    await cdp.eval(`JSON.stringify({
      tabs: [...document.querySelectorAll('.settings-tab')].map(t => t.textContent.trim()),
      groups: [...document.querySelectorAll('.settings-group-label')].map(t => t.textContent.trim()),
      cards: [...document.querySelectorAll('.settings-hub-card .settings-hub-title')].map(t => t.textContent.trim()),
      hub: document.querySelectorAll('.settings-hub-cards').length,
    })`),
  );
  check(
    "the settings are a hub of cards with a grouped navigation",
    tabs.hub >= 2 && tabs.groups.length >= 2 && tabs.cards.length >= 6,
    `${tabs.hub} groups, ${tabs.cards.length} cards — ${tabs.groups.join(" / ")}`,
  );
  check(
    "the settings navigation covers the screens that work",
    tabs.tabs.length >= 8,
    tabs.tabs.join(" | "),
  );
  for (const [id, label] of [
    ["preferences", "Preferences"],
    ["local-models", "Ollama"],
    ["ai-providers", "AI Providers"],
    ["permissions", "Permissions"],
    ["voice", "Voice & avatar"],
    ["appearance", "Appearance"],
    ["advanced", "Advanced"],
    ["shortcuts", "Keyboard shortcuts"],
    ["updates", "Updates"],
    ["account", "Account"],
  ]) {
    await cdp.eval(`document.querySelector('[data-settings-tab="${id}"]').click()`);
    /* The screen fills itself in when its data arrives, so the check waits
       for the content rather than for a fixed number of seconds. */
    await cdp.eval(`(async () => {
      for (let i = 0; i < 60; i++) {
        const body = document.querySelector('#settings-body');
        const text = (body?.innerText || '').trim();
        if (text && text !== 'Loading…') return true;
        await new Promise(r => setTimeout(r, 250));
      }
      return false;
    })()`);
    await sleep(400);
    const tab = JSON.parse(
      await cdp.eval(`(() => {
        const body = document.querySelector('#settings-body');
        const text = body ? body.innerText.trim() : '';
        return JSON.stringify({
          chars: text.length,
          head: text.replace(/\\s+/g, ' ').slice(0, 60),
        });
      })()`),
    );
    check(
      `the ${label} screen shows real content`,
      tab.chars > 40,
      `${tab.chars} chars — ${tab.head}`,
    );
  }

  /* The updates screen carries the update card for the sidecar. */
  await cdp.eval(`document.querySelector('[data-settings-tab="updates"]').click()`);
  await sleep(2000);
  const engines = JSON.parse(
    await cdp.eval(`JSON.stringify({
      cards: document.querySelectorAll('.engine-card').length,
      modes: [...document.querySelectorAll('#engine-update-mode option')].map(o => o.value),
      mode: document.querySelector('#engine-update-mode')?.value,
      connects: [...document.querySelectorAll('.engine-card .mcp-detail-line')].map(l => l.innerText.replace(/\\s+/g,' ').trim()).filter(t => t.startsWith('Connects to')),
      checkDisabled: document.querySelector('#engine-check')?.disabled,
    })`),
  );
  check(
    "the updates screen shows a card for each engine",
    engines.cards === 2,
    `${engines.cards} cards`,
  );
  check(
    "each engine says what it connects to",
    engines.connects.length === 2,
    engines.connects.join(" | "),
  );
  check(
    "the update mode offers Off, Notify me and Install when idle",
    engines.modes.join(",") === "off,notify,install_when_idle",
    engines.modes.join(","),
  );
  check(
    "the update mode is Off by default and the check button says so",
    engines.mode === "off" && engines.checkDisabled === true,
    `mode=${engines.mode} checkDisabled=${engines.checkDisabled}`,
  );

  console.log("\n== the composer's add menu ==");
  await openAConversation();
  await cdp.eval(`document.querySelector('#chat-attach').click()`);
  await sleep(1200);
  const addMenu = JSON.parse(
    await cdp.eval(`JSON.stringify({
      open: !document.querySelector('#modal-backdrop').hidden,
      entries: [...document.querySelectorAll('#modal-body .card-tile strong')].map(e => e.textContent.trim()),
    })`),
  );
  check(
    "the add menu offers files, skills and connectors",
    addMenu.open && addMenu.entries.length >= 3,
    addMenu.entries.join(" | "),
  );
  await cdp.eval(`document.querySelector('#modal-close').click()`);
  await sleep(500);

  console.log("\n== the MCP sheet ==");
  await cdp.eval(`document.querySelector('[data-view="mcp"]').click()`);
  await sleep(2200);
  const sheet = JSON.parse(
    await cdp.eval(`(() => {
      const sheet = document.querySelector('#mcp-sheet');
      const remote = document.querySelector('#mcp-remote-fields');
      const local = document.querySelector('#mcp-local-fields');
      const segs = [...document.querySelectorAll('.segmented .seg')].map(b => b.dataset.mcpType);
      const actions = [...document.querySelectorAll('.mcp-sheet-footer .connect-btn')]
        .map(b => b.textContent.trim());
      const sheetBox = sheet ? sheet.getBoundingClientRect() : null;
      const actionBox = document.querySelector('.mcp-sheet-footer')?.getBoundingClientRect();
      const nameField = document.querySelector('#mcp-name');
      const commandField = document.querySelector('#mcp-command');
      const collapses = [...document.querySelectorAll('.mcp-collapse > summary')]
        .map(s => s.textContent.replace(/\\s+/g, ' ').trim());
      const footerButtons = [...document.querySelectorAll('.mcp-sheet-footer .connect-btn')]
        .map(b => {
          const box = b.getBoundingClientRect();
          return { text: b.textContent.trim(), height: Math.round(box.height) };
        });
      const titleBox = document.querySelector('.mcp-sheet-title')?.getBoundingClientRect();
      const bodyBox = document.querySelector('.mcp-sheet-body')?.getBoundingClientRect();
      return JSON.stringify({
        title: document.querySelector('.mcp-sheet h3')?.textContent,
        segs,
        remoteVisible: !!remote && !remote.hidden,
        localVisible: !!local && !local.hidden,
        actions,
        actionsInView: !!actionBox && !!sheetBox && actionBox.bottom <= sheetBox.bottom + 1,
        nameEmpty: nameField ? nameField.value === '' : false,
        namePlaceholder: nameField ? nameField.placeholder : '',
        commandPlaceholder: commandField ? commandField.placeholder : '',
        hasArgumentsField: !!document.querySelector('#mcp-args'),
        collapses,
        footerButtons,
        titleAboveBody: !!titleBox && !!bodyBox && titleBox.bottom <= bodyBox.top + 1,
        bodyScrolls: (() => {
          const body = document.querySelector('.mcp-sheet-body');
          if (!body) return false;
          return getComputedStyle(body).overflowY === 'auto' || getComputedStyle(body).overflowY === 'scroll';
        })(),
      });
    })()`),
  );
  check(
    "the sheet is titled Add MCP server and offers the two types",
    sheet.title === "Add MCP server" && sheet.segs.join(",") === "remote,local",
    `${sheet.title} / ${sheet.segs.join(",")}`,
  );
  check(
    "the name starts empty and the placeholder carries no sample value",
    sheet.nameEmpty && /e\.g\./i.test(sheet.namePlaceholder) &&
      !/github|copilot|notes-sync|notion/i.test(sheet.namePlaceholder),
    `empty=${sheet.nameEmpty} placeholder=${JSON.stringify(sheet.namePlaceholder)}`,
  );
  check(
    "a remote server shows only the URL fields",
    sheet.remoteVisible && !sheet.localVisible,
    `remote=${sheet.remoteVisible} local=${sheet.localVisible}`,
  );
  check(
    "the add sheet has no permissions row and no network fields",
    !sheet.collapses.some((text) => /permissions/i.test(text)),
    `sections: ${sheet.collapses.join(" | ")}`,
  );
  check(
    "the sign-in section belongs to the remote server only",
    sheet.remoteVisible && sheet.collapses.some((text) => /oauth on this device/i.test(text)),
    `sections: ${sheet.collapses.join(" | ")}`,
  );
  check(
    "Test connection, Cancel and Add server are visible without scrolling",
    sheet.actions.length === 3 && sheet.actionsInView,
    sheet.actions.join(" / "),
  );
  check(
    "each footer button is on one line",
    sheet.footerButtons.every((button) => button.height <= 40),
    sheet.footerButtons.map((b) => `${b.text}:${b.height}px`).join(" "),
  );
  check(
    "the title stays put and the body of the sheet scrolls",
    sheet.titleAboveBody && sheet.bodyScrolls,
    `titleFixed=${sheet.titleAboveBody} bodyScrolls=${sheet.bodyScrolls}`,
  );

  await cdp.eval(`document.querySelector('[data-mcp-type="local"]').click()`);
  await sleep(400);
  const localSheet = JSON.parse(
    await cdp.eval(`(() => {
      const remote = document.querySelector('#mcp-remote-fields');
      const local = document.querySelector('#mcp-local-fields');
      const oauth = document.querySelector('#mcp-oauth');
      const visible = (el) => !!el && el.getBoundingClientRect().height > 0;
      return JSON.stringify({
        remoteVisible: visible(remote),
        localVisible: visible(local),
        oauthVisible: visible(oauth),
        hasArgumentsField: !!document.querySelector('#mcp-args'),
        commandFields: document.querySelectorAll('#mcp-local-fields input').length,
      });
    })()`),
  );
  check(
    "a local process shows only the command fields",
    !localSheet.remoteVisible && localSheet.localVisible,
    `remote=${localSheet.remoteVisible} local=${localSheet.localVisible}`,
  );
  check(
    "a local server has one command line and no arguments field",
    !localSheet.hasArgumentsField && localSheet.commandFields === 1,
    `fields=${localSheet.commandFields} separateArgs=${localSheet.hasArgumentsField}`,
  );
  check(
    "a local server has no sign-in row",
    !localSheet.oauthVisible,
    `oauthVisible=${localSheet.oauthVisible}`,
  );

  await cdp.eval(`document.querySelector('[data-mcp-type="remote"]').click()`);
  await sleep(300);

  console.log("\n== the empty conversation ==");
  /* A conversation with nothing in it is made for this check, so the check
     does not depend on what the person left in the rail. */
  const EMPTY_TITLE = `Empty by the smoke test ${Date.now().toString(36)}`;
  await cdp.eval(`fetch('/api/sessions', {
    method: 'POST',
    headers: {'Content-Type':'application/json'},
    body: JSON.stringify({title: ${JSON.stringify(EMPTY_TITLE)}}),
  }).then(r => r.ok)`);
  await sleep(1500);
  /* The session was made outside the app, so the rail learns about it from
     its own poll (every 30 s). The test waits for the row instead of
     assuming it is there at once. */
  let emptyOpened = false;
  for (let attempt = 0; attempt < 80 && !emptyOpened; attempt++) {
    emptyOpened = JSON.parse(
      await cdp.eval(`(() => {
        document.querySelectorAll('#rail-projects .workspace-toggle').forEach((a) => {
          if (a.getAttribute('aria-expanded') === 'false') a.click();
        });
        const link = [...document.querySelectorAll('#rail-projects .session-link, #rail-pinned .session-link')]
          .find(el => el.innerText.trim() === ${JSON.stringify(EMPTY_TITLE)});
        if (link) { link.click(); return true; }
        return false;
      })()`),
    );
    if (!emptyOpened) await sleep(500);
  }
  await sleep(1500);
  const emptyState = JSON.parse(
    await cdp.eval(`(() => {
      const composer = document.querySelector('.composer');
      const input = document.querySelector('#chat-input');
      const log = document.querySelector('#chat-log');
      const visible = (el) => !!el && el.getBoundingClientRect().height > 0;
      return JSON.stringify({
        composerVisible: visible(composer),
        inputEmpty: input ? input.value === '' : false,
        placeholder: input ? input.placeholder : '',
        logEmpty: document.querySelectorAll('#chat-log .msg-user, #chat-log .msg-agent').length === 0,
        attach: !!document.querySelector('#chat-attach'),
        modelPicker: !!document.querySelector('#chat-model'),
        modelLabel: document.querySelector('#chat-model-label')?.textContent.trim() || '',
        enginePicker: !!document.querySelector('#chat-engine'),
      });
    })()`),
  );
  check(
    "the session opens with an empty composer and a clear prompt",
    emptyState.composerVisible && emptyState.inputEmpty && emptyState.logEmpty,
    JSON.stringify(emptyState),
  );
  check(
    "the composer carries one model chip with the effort, and the attach control",
    emptyState.attach && emptyState.modelPicker && !emptyState.enginePicker && emptyState.modelLabel.includes("·"),
    JSON.stringify(emptyState),
  );

  console.log("\n== the composer ==");
  const typed = await cdp.eval(`(() => {
    const input = document.querySelector('#chat-input');
    input.value = 'A first message for the smoke test';
    input.dispatchEvent(new Event('input', {bubbles:true}));
    const before = document.querySelector('#chat-log').children.length;
    return JSON.stringify({value: input.value.length > 0, before});
  })()`);
  check(
    "the composer takes what the person types",
    JSON.parse(typed).value,
    typed,
  );
  await cdp.eval(`document.querySelector('#chat-input').value = ''`);

  console.log("\n== chat ==");
  await cdp.eval(`(() => {
    const ta = document.querySelector('#chat-input');
    ta.value = 'Reply with exactly: SMOKE OK';
    ta.dispatchEvent(new Event('input', {bubbles:true}));
    document.querySelector('#chat-send').click();
    return true;
  })()`);
  // Wait for a reply. The engine may be slow when it falls back from the
  // sidecar to the in-process one, so the wait is generous. The reply
  // streams, so wait for the run to finish before reading the last line.
  let reply = null;
  const startedAt = Date.now();
  for (let i = 0; i < 100; i++) {
    await sleep(3000);
    reply = JSON.parse(
      await cdp.eval(`(() => {
        const busy = document.querySelector('#chat-send').classList.contains('busy');
        const all = [...document.querySelectorAll('#chat-log .msg-agent .text')]
          .map(el => el.innerText.trim());
        /* A failed request is an answer too: waiting for it for five
           minutes says nothing that the error does not say better. */
        const failed = all.find(t => t.startsWith('The request failed')) || null;
        const lines = all
          .filter(t => t && t !== 'Thinking\\u2026')
          .filter(t => !t.startsWith('The request failed') && t !== 'Stopped.');
        return JSON.stringify({ busy, lines: lines.length,
          last: lines[lines.length - 1] || null, failed });
      })()`),
    );
    if (!reply.busy && (reply.lines > 0 || reply.failed)) break;
  }
  const seconds = Math.round((Date.now() - startedAt) / 1000);
  check(
    "a message gets a reply from the engine",
    !reply.busy && reply.lines > 0,
    reply.failed
      ? `the request failed after ${seconds}s: ${reply.failed.slice(0, 120)}`
      : reply.last
        ? `${reply.last.slice(0, 40)} after ${seconds}s`
        : `no reply after ${seconds}s`,
  );
  check(
    "the reply is the answer text, not a serialised object",
    typeof reply.last === "string" && !/^\[object /.test(reply.last),
    JSON.stringify(reply.last).slice(0, 60),
  );

  const afterChat = JSON.parse(
    await cdp.eval(`JSON.stringify({
      rows: document.querySelectorAll('#chat-log .msg-user, #chat-log .msg-agent').length,
      stageVisible: getComputedStyle(document.querySelector('#stage-body')).display !== 'none',
    })`),
  );
  check(
    "the transcript holds the exchange and the avatar is on screen",
    afterChat.rows >= 2 && afterChat.stageVisible,
    JSON.stringify(afterChat),
  );

  console.log("\n== conversations ==");
  /* A unique name per run, so a leftover from an earlier run cannot make a
     later assertion pass on the wrong row. */
  const RENAMED = `Renamed by the smoke test ${Date.now().toString(36)}`;
  const menuOpened = JSON.parse(
    await cdp.eval(`(() => {
      const row = document.querySelector('#rail-projects .workspace-session, #rail-pinned .sidebar-row');
      if (!row) return JSON.stringify({ opened: false, items: [] });
      row.querySelector('.session-more').click();
      const menu = document.querySelector('.session-menu');
      return JSON.stringify({
        opened: !!menu,
        items: menu ? [...menu.querySelectorAll('.session-menu-item')].map((b) => b.textContent) : [],
      });
    })()`),
  );
  check(
    "a conversation row offers pin, rename and delete",
    menuOpened.opened &&
      menuOpened.items.length === 3 &&
      menuOpened.items.includes("Rename session") &&
      menuOpened.items.includes("Delete session") &&
      menuOpened.items.some((t) => t === "Pin session" || t === "Unpin session"),
    JSON.stringify(menuOpened),
  );

  await cdp.eval(`(() => {
    [...document.querySelectorAll('.session-menu-item')].find((b) => b.textContent === 'Rename session').click();
    const field = document.querySelector('#rename-session-input');
    field.value = '${RENAMED}';
    field.dispatchEvent(new Event('input', {bubbles:true}));
    document.querySelector('#rename-save').click();
    return true;
  })()`);
  await sleep(1500);
  const renamed = JSON.parse(
    await cdp.eval(`JSON.stringify({
      modalClosed: document.querySelector('#modal-backdrop').hidden,
      titles: [...document.querySelectorAll('#rail-projects .workspace-session .label, #rail-pinned .label')].map((el) => el.textContent),
    })`),
  );
  check(
    "a conversation can be renamed and the rail shows the new name",
    renamed.modalClosed && renamed.titles.includes(RENAMED),
    JSON.stringify(renamed.titles.slice(0, 3)),
  );

  const pinClicked = JSON.parse(
    await cdp.eval(`(() => {
      const row = [...document.querySelectorAll('#rail-projects .workspace-session, #rail-pinned .sidebar-row')]
        .find((r) => r.querySelector('.label')?.textContent === '${RENAMED}');
      if (!row) return JSON.stringify({ clicked: false });
      row.querySelector('.session-more').click();
      [...document.querySelectorAll('.session-menu-item')].find((b) => b.textContent === 'Pin session').click();
      return JSON.stringify({ clicked: true });
    })()`),
  );
  await sleep(1500);
  const pinned = JSON.parse(
    await cdp.eval(`JSON.stringify({
      groupHidden: document.querySelector('#rail-pinned-group').hidden,
      pinnedTitles: [...document.querySelectorAll('#rail-pinned .label')].map((el) => el.textContent),
      recentTitles: [...document.querySelectorAll('#rail-projects .workspace-session .label')].map((el) => el.textContent),
    })`),
  );
  check(
    "pinning moves a conversation into its own group and out of its workspace",
    pinClicked.clicked &&
      pinned.groupHidden === false &&
      pinned.pinnedTitles.includes(RENAMED) &&
      !pinned.recentTitles.includes(RENAMED),
    JSON.stringify({ clicked: pinClicked.clicked, pinned: pinned.pinnedTitles, recent: pinned.recentTitles.slice(0, 3) }),
  );

  await cdp.eval(`(() => {
    const row = [...document.querySelectorAll('#rail-pinned .sidebar-row')]
      .find((r) => r.querySelector('.label')?.textContent === '${RENAMED}');
    if (!row) return false;
    row.querySelector('.session-more').click();
    [...document.querySelectorAll('.session-menu-item')].find((b) => b.textContent === 'Unpin session').click();
    return true;
  })()`);
  await sleep(1500);
  const unpinned = JSON.parse(
    await cdp.eval(`JSON.stringify({
      groupHidden: document.querySelector('#rail-pinned-group').hidden,
      recentTitles: [...document.querySelectorAll('#rail-projects .workspace-session .label, #rail-pinned .label')].map((el) => el.textContent),
    })`),
  );
  check(
    "unpinning returns the conversation to its workspace",
    unpinned.groupHidden === true && unpinned.recentTitles.includes(RENAMED),
    JSON.stringify(unpinned.recentTitles.slice(0, 3)),
  );

  await cdp.eval(`(() => {
    const row = [...document.querySelectorAll('#rail-projects .workspace-session, #rail-pinned .sidebar-row')]
      .find((r) => r.querySelector('.label')?.textContent === '${RENAMED}');
    if (!row) return false;
    row.querySelector('.session-more').click();
    [...document.querySelectorAll('.session-menu-item')].find((b) => b.textContent === 'Delete session').click();
    return true;
  })()`);
  await sleep(800);
  const asking = JSON.parse(
    await cdp.eval(`JSON.stringify({
      title: document.querySelector('#modal-title')?.textContent,
      body: document.querySelector('#modal-body')?.textContent || '',
      stillThere: [...document.querySelectorAll('#rail-projects .workspace-session .label, #rail-pinned .label')]
        .some((el) => el.textContent === '${RENAMED}'),
    })`),
  );
  check(
    "deleting asks in the app's own dialog before anything is removed",
    asking.title === "Delete conversation" && /cannot be recovered/.test(asking.body) && asking.stillThere,
    JSON.stringify({ title: asking.title, stillThere: asking.stillThere }),
  );

  await cdp.eval(`document.querySelector('#delete-cancel')?.click()`);
  await sleep(600);
  const cancelled = JSON.parse(
    await cdp.eval(`JSON.stringify({
      modalClosed: document.querySelector('#modal-backdrop').hidden,
      stillThere: [...document.querySelectorAll('#rail-projects .workspace-session .label, #rail-pinned .label')]
        .some((el) => el.textContent === '${RENAMED}'),
    })`),
  );
  check(
    "cancelling the delete leaves the conversation in place",
    cancelled.modalClosed && cancelled.stillThere,
    JSON.stringify(cancelled),
  );

  console.log("\n== drafts ==");
  /* A draft belongs to the conversation it was typed in, so it has to
     survive leaving that conversation and coming back to it. */
  const DRAFT = `Draft kept by the smoke test ${Date.now().toString(36)}`;
  await cdp.eval(`(() => {
    const row = [...document.querySelectorAll('#rail-projects .workspace-session, #rail-pinned .sidebar-row')]
      .find((r) => r.querySelector('.label')?.textContent === '${RENAMED}');
    if (!row) return false;
    row.querySelector('.session-link').click();
    return true;
  })()`);
  await sleep(900);
  await cdp.eval(`(() => {
    const field = document.querySelector('#chat-input');
    field.value = '${DRAFT}';
    field.dispatchEvent(new Event('input', {bubbles:true}));
    return true;
  })()`);
  /* The draft is saved a moment after typing stops. */
  await sleep(2200);
  await cdp.eval(`(() => {
    document.querySelector('#rail-new-chat')?.click();
    return true;
  })()`);
  await sleep(1400);
  const away = JSON.parse(
    await cdp.eval(`JSON.stringify({
      composer: document.querySelector('#chat-input')?.value || '',
    })`),
  );
  await cdp.eval(`(() => {
    const row = [...document.querySelectorAll('#rail-projects .workspace-session, #rail-pinned .sidebar-row')]
      .find((r) => r.querySelector('.label')?.textContent === '${RENAMED}');
    if (!row) return false;
    row.querySelector('.session-link').click();
    return true;
  })()`);
  await sleep(1400);
  const back = JSON.parse(
    await cdp.eval(`JSON.stringify({
      composer: document.querySelector('#chat-input')?.value || '',
    })`),
  );
  check(
    "a draft stays with its conversation when you come back to it",
    away.composer === "" && back.composer === DRAFT,
    JSON.stringify({ away: away.composer, back: back.composer }),
  );

  console.log("\n== the command palette ==");
  await cdp.eval(
    `document.dispatchEvent(new KeyboardEvent('keydown', {key:'k', ctrlKey:true, bubbles:true}))`,
  );
  await sleep(700);
  const palette = JSON.parse(
    await cdp.eval(`JSON.stringify({
      title: document.querySelector('#modal-title')?.textContent,
      placeholder: document.querySelector('#palette-input')?.placeholder,
      focused: document.activeElement?.id,
      groups: [...document.querySelectorAll('.palette-group')].map((g) => g.textContent),
      rows: [...document.querySelectorAll('.palette-row')].map((r) => r.querySelector('.palette-title')?.textContent),
    })`),
  );
  check(
    "Ctrl+K opens the command palette with the screens, the conversations and the actions",
    palette.title === "Quick actions" &&
      palette.placeholder === "Search actions and settings…" &&
      palette.focused === "palette-input" &&
      palette.groups.includes("Screens") &&
      palette.groups.includes("Actions") &&
      palette.rows.includes("Board"),
    JSON.stringify({ title: palette.title, groups: palette.groups, rows: palette.rows.slice(0, 4) }),
  );

  await cdp.eval(`(() => {
    const field = document.querySelector('#palette-input');
    field.value = 'automation';
    field.dispatchEvent(new Event('input', {bubbles:true}));
    return true;
  })()`);
  await sleep(400);
  const filtered = JSON.parse(
    await cdp.eval(`JSON.stringify({
      rows: [...document.querySelectorAll('.palette-row')].map((r) => r.querySelector('.palette-title')?.textContent),
      active: document.querySelector('.palette-row.active')?.querySelector('.palette-title')?.textContent,
    })`),
  );
  check(
    "the palette filters as you type and keeps the first match selected",
    filtered.rows.includes("Automations") && filtered.active === filtered.rows[0],
    JSON.stringify(filtered),
  );

  await cdp.eval(
    `document.querySelector('#palette-input').dispatchEvent(new KeyboardEvent('keydown', {key:'Enter', bubbles:true}))`,
  );
  await sleep(1400);
  const ran = JSON.parse(
    await cdp.eval(`JSON.stringify({
      modalClosed: document.querySelector('#modal-backdrop')?.hidden,
      view: [...document.querySelectorAll('.view')].filter((v) => !v.hidden).map((v) => v.id),
    })`),
  );
  check(
    "Enter runs the selected entry and closes the palette",
    ran.modalClosed && ran.view.includes("view-automations"),
    JSON.stringify(ran),
  );

  await cdp.eval(
    `document.dispatchEvent(new KeyboardEvent('keydown', {key:'n', ctrlKey:true, bubbles:true}))`,
  );
  await sleep(700);
  const newChat = JSON.parse(
    await cdp.eval(`JSON.stringify({
      screen: !document.querySelector('#view-new')?.hidden,
      field: !!document.querySelector('#new-input'),
      title: document.querySelector('#topbar-title')?.textContent,
    })`),
  );
  check(
    "Ctrl+N opens the new-session screen and creates nothing",
    newChat.screen && newChat.field && newChat.title === "New session",
    JSON.stringify(newChat),
  );

  await cdp.eval(
    `document.dispatchEvent(new KeyboardEvent('keydown', {key:'F', ctrlKey:true, shiftKey:true, bubbles:true}))`,
  );
  await sleep(700);
  const search = JSON.parse(
    await cdp.eval(`JSON.stringify({
      title: document.querySelector('#modal-title')?.textContent,
      field: !!document.querySelector('#session-search-input'),
    })`),
  );
  check(
    "Ctrl+Shift+F opens the session search the rail button promises",
    search.title === "Search sessions" && search.field,
    JSON.stringify(search),
  );
  await cdp.eval(`document.querySelector('#modal-backdrop')?.click()`);
  await sleep(400);
  await openAConversation();

  console.log("\n== the model that answered ==");
  const provenance = JSON.parse(
    await cdp.eval(`JSON.stringify({
      chosen: document.querySelector('#status-model-chosen')?.textContent,
      used: document.querySelector('#status-model-used')?.textContent,
      pill: document.querySelector('#engine-pill-label')?.textContent,
    })`),
  );
  check(
    "the chosen model and the model that answered are both shown",
    !!provenance.chosen && !!provenance.used && provenance.used !== "No reply yet",
    `chosen=${provenance.chosen} used=${provenance.used}`,
  );
  check(
    "the status chip names the engine and its state",
    /·/.test(provenance.pill || ""),
    provenance.pill,
  );

  console.log("\n== the avatar panel ==");
  const dock = JSON.parse(
    await cdp.eval(`(() => {
      const app = document.querySelector('#app');
      /* The stage is put back first, so the measurement does not depend on
         what an earlier run left behind. */
      if (app.classList.contains('avatar-collapsed')) {
        document.querySelector('#avatar-panel-toggle').click();
      }
      const before = app.classList.contains('avatar-collapsed');
      document.querySelector('#avatar-panel-toggle').click();
      const after = app.classList.contains('avatar-collapsed');
      const width = Math.round(document.querySelector('#right-panel').getBoundingClientRect().width);
      document.querySelector('#avatar-panel-toggle').click();
      return JSON.stringify({ before, after, width,
        back: app.classList.contains('avatar-collapsed') });
    })()`),
  );
  check(
    "the avatar panel collapses and comes back",
    !dock.before && dock.after && !dock.back,
    JSON.stringify(dock),
  );

  const collapsed = JSON.parse(
    await cdp.eval(`(async () => {
      const app = document.querySelector('#app');
      if (!app.classList.contains('avatar-collapsed')) {
        document.querySelector('#avatar-panel-toggle').click();
      }
      /* The panel narrows over 180 ms, so the measurement waits for the
         transition to settle. */
      await new Promise((resolve) => setTimeout(resolve, 400));
      const panel = document.querySelector('#right-panel');
      const stage = document.querySelector('#stage-body');
      const canvas = document.querySelector('#avatar-webgl');
      const panelBox = panel.getBoundingClientRect();
      const stageBox = stage.getBoundingClientRect();
      const canvasBox = canvas.getBoundingClientRect();
      const result = {
        panelWidth: Math.round(panelBox.width),
        panelOverflow: getComputedStyle(panel).overflow,
        stageWidth: Math.round(stageBox.width),
        stageHeight: Math.round(stageBox.height),
        canvasWidth: Math.round(canvasBox.width),
        canvasHeight: Math.round(canvasBox.height),
        canvasInsidePanel:
          canvasBox.left >= panelBox.left - 1 &&
          canvasBox.right <= panelBox.right + 1 &&
          canvasBox.top >= panelBox.top - 1 &&
          canvasBox.bottom <= panelBox.bottom + 1,
      };
      if (!app.classList.contains('avatar-collapsed')) {
        document.querySelector('#avatar-panel-toggle').click();
      }
      return JSON.stringify(result);
    })()`),
  );
  check(
    "the collapsed avatar is a round tile that stays inside its panel",
    collapsed.panelOverflow === "hidden" &&
      collapsed.canvasInsidePanel &&
      Math.abs(collapsed.canvasWidth - collapsed.canvasHeight) <= 2 &&
      collapsed.canvasWidth <= collapsed.panelWidth &&
      collapsed.panelWidth <= 80,
    JSON.stringify(collapsed),
  );

  console.log("\n== the room comes back as it was left ==");
  /* The stage and the project are part of the room, so they come back the
     way they were left rather than the way they were first seen. */
  await cdp.eval(`(() => {
    const app = document.querySelector('#app');
    if (!app.classList.contains('avatar-collapsed')) {
      document.querySelector('#avatar-panel-toggle').click();
    }
    return true;
  })()`);
  await sleep(1400);
  await cdp.send("Page.reload", { ignoreCache: true });
  await sleep(9000);
  /* The reload brings the lock screen back, so the test signs in again
     before it looks at the room. */
  await signInIfNeeded(cdp);
  const stageBack = JSON.parse(
    await cdp.eval(`JSON.stringify({
      collapsed: document.querySelector('#app')?.classList.contains('avatar-collapsed'),
    })`),
  );
  check(
    "the stage is still minimized after the page is opened again",
    stageBack.collapsed === true,
    JSON.stringify(stageBack),
  );
  /* Put the stage back, so the rest of the test sees the room as it is
     normally used. */
  await cdp.eval(`(() => {
    const app = document.querySelector('#app');
    if (app.classList.contains('avatar-collapsed')) {
      document.querySelector('#avatar-panel-toggle').click();
    }
    return true;
  })()`);
  await sleep(1400);

  const project = JSON.parse(
    await cdp.eval(`(() => {
      const link = document.querySelector('#rail-projects .session-link');
      if (!link) return JSON.stringify({ error: 'no project in the rail' });
      const name = link.querySelector('.label')?.textContent || '';
      link.click();
      return JSON.stringify({ name });
    })()`),
  );
  await sleep(1800);
  const breadcrumb = JSON.parse(
    await cdp.eval(`JSON.stringify({
      top: document.querySelector('#topbar-workspace')?.textContent,
    })`),
  );
  check(
    "the top bar names the project that is open",
    !!project.name && breadcrumb.top === project.name,
    JSON.stringify({ project: project.name, top: breadcrumb.top }),
  );

  await cdp.send("Page.reload", { ignoreCache: true });
  await sleep(9000);
  await signInIfNeeded(cdp);
  const projectBack = JSON.parse(
    await cdp.eval(`JSON.stringify({
      top: document.querySelector('#topbar-workspace')?.textContent,
    })`),
  );
  check(
    "the project that was open last is the one that opens now",
    !!project.name && projectBack.top === project.name,
    JSON.stringify({ project: project.name, top: projectBack.top }),
  );

  console.log("\n== the approval gate ==");
  const approvals = JSON.parse(
    await cdp.eval(`fetch('/api/approvals').then(r => r.json()).then(a => JSON.stringify({ count: a.count, states: (a.pending || []).map(p => p.state) }))`),
  );
  check(
    "the approval gate answers and reports how many requests are waiting",
    typeof approvals.count === "number",
    `${approvals.count} pending`,
  );
  check(
    "every request says whether it is still waiting or was left over from a previous run",
    approvals.states.every((state) => state === "waiting" || state === "abandoned"),
    JSON.stringify(approvals.states),
  );

  /* Withdrawing a grant has to reach the sidecar's own memory, because
     the sidecar remembers an "always" answer itself. The answer says
     what happened there, so the person is not left guessing. */
  const revoked = JSON.parse(
    await cdp.eval(`fetch('/api/approvals/revoke', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ capability: 'shell' }),
    }).then(r => r.json()).then(a => JSON.stringify({ ok: a.ok, sidecar: a.sidecar }))`),
  );
  check(
    "withdrawing a grant says what happened to the sidecar's own memory of it",
    revoked.ok === false &&
      !!revoked.sidecar &&
      ["nothing_to_clear", "cleared", "could_not_clear"].includes(revoked.sidecar.state),
    JSON.stringify(revoked),
  );

  console.log("\n== the MCP table ==");
  await cdp.eval(`document.querySelector('[data-view="mcp"]').click()`);
  await sleep(2200);
  const table = JSON.parse(
    await cdp.eval(`(() => {
      const rows = [...document.querySelectorAll('.mcp-table tbody tr[data-mcp-row]')];
      const status = rows.map(r => r.querySelector('.mcp-status')?.innerText.trim() || '');
      const actions = rows.map(r => [...r.querySelectorAll('.mcp-action button')]
        .map(b => b.textContent.trim()).join('+'));
      const raw = status.join(' | ');
      return JSON.stringify({
        rows: rows.length,
        status,
        actions,
        rawHasHttp: /HTTP|\\b401\\b|\\b403\\b|https?:\\/\\//i.test(raw),
        rawHasError: /error sending request|request failed/i.test(raw),
        connectedWithSignIn: rows.some((r, i) =>
          /Connected/.test(status[i]) && /Sign in/.test(actions[i])),
        failedWithoutRetry: rows.some((r, i) =>
          /Could not reach/.test(status[i]) && !/Retry/.test(actions[i])),
        needsSignInWithoutSignIn: rows.some((r, i) =>
          /Needs sign-in/.test(status[i]) && !/Sign in/.test(actions[i])),
      });
    })()`),
  );
  check(
    "the status column holds no raw HTTP status, URL or transport error",
    !table.rawHasHttp && !table.rawHasError,
    table.status.join(" | "),
  );
  if (table.rows > 0) {
    check(
      "a connected row offers Disable, not Sign in",
      !table.connectedWithSignIn,
      table.actions.join(" | "),
    );
    check(
      "a failed row offers Retry",
      !table.failedWithoutRetry,
      table.actions.join(" | "),
    );
    check(
      "a row that needs a sign-in offers Sign in",
      !table.needsSignInWithoutSignIn,
      table.actions.join(" | "),
    );
  }

  console.log("\n== the voice and the mouth ==");
  await cdp.eval(`document.querySelector('#profile-button').click()`);
  await sleep(1800);
  await cdp.eval(`document.querySelector('[data-settings-tab="voice"]').click()`);
  await sleep(1800);
  const mouth = await cdp.eval(`(async () => {
    const stage = document.querySelector('#stage-body');
    const before = stage ? stage.dataset.mouth : null;
    document.querySelector('#voice-speak').click();
    /* The mouth is driven from the viseme frames of the voice engine, on
       the audio clock. */
    let moved = false;
    for (let i = 0; i < 40; i++) {
      await new Promise(r => setTimeout(r, 250));
      const value = stage ? stage.dataset.mouth : null;
      if (value !== undefined && value !== null && Number(value) > 0) { moved = true; break; }
    }
    const after = stage ? stage.dataset.mouth : null;
    const viseme = stage ? stage.dataset.viseme : null;
    return JSON.stringify({ before, after, viseme, moved });
  })()`);
  const mouthResult = JSON.parse(mouth);
  check(
    "the voice moves the mouth while it speaks",
    mouthResult.moved === true,
    `mouth=${mouthResult.after} viseme=${mouthResult.viseme}`,
  );

  console.log("\n== the effort control ==");
  const effort = JSON.parse(
    await cdp.eval(`(async () => {
      const data = await fetch('/api/models').then(r => r.json());
      const withLevels = (data.models || []).find(m => (m.effort_levels || []).length);
      const without = (data.models || []).find(m => !(m.effort_levels || []).length);
      if (!withLevels) return JSON.stringify({ error: 'no model with levels' });
      await fetch('/api/models/select', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ model: withLevels.id, effort: null }),
      });
      return JSON.stringify({
        withLevels: withLevels.id,
        levels: withLevels.effort_levels,
        source: withLevels.effort_source,
        without: without ? without.id : null,
      });
    })()`),
  );
  check(
    "a model with documented levels carries its source and stays unverified",
    !effort.error &&
      Array.isArray(effort.levels) &&
      effort.levels.length > 0 &&
      !!effort.source?.url &&
      effort.source?.verified === false,
    `${effort.withLevels} -> ${(effort.levels || []).join("/")} (${effort.source?.url || "no source"})`,
  );

  await cdp.send('Page.reload', { ignoreCache: true });
  await sleep(9000);
  await signInIfNeeded(cdp);
  await openAConversation();
  await cdp.eval(`document.querySelector('#chat-model').click()`);
  await sleep(900);
  const modelPopover = JSON.parse(
    await cdp.eval(`JSON.stringify({
      open: !!document.querySelector('.model-popover'),
      focused: document.activeElement?.id || '',
      rows: document.querySelectorAll('.model-popover .model-row').length,
      groups: [...document.querySelectorAll('.model-popover .model-group-head')].map(e => e.textContent.trim()),
      pins: document.querySelectorAll('.model-popover [data-pin-model]').length,
      effort: document.querySelector('#model-effort')?.textContent.trim() || '',
      connect: !!document.querySelector('#model-connect-provider'),
      all: !!document.querySelector('#model-all-models'),
    })`),
  );
  check(
    "the model picker is a popover with a focused search, one flat list of models and a pin on each",
    modelPopover.open &&
      modelPopover.focused === "model-search" &&
      modelPopover.rows >= 1 &&
      modelPopover.groups.includes("All models") &&
      modelPopover.pins === modelPopover.rows &&
      /Effort/.test(modelPopover.effort) &&
      modelPopover.connect &&
      modelPopover.all,
    JSON.stringify(modelPopover),
  );

  await cdp.eval(`document.querySelector('#model-effort').click()`);
  await sleep(800);
  const effortMenu = JSON.parse(
    await cdp.eval(`JSON.stringify({
      open: !!document.querySelector('.effort-popover'),
      back: !!document.querySelector('#effort-back'),
      options: document.querySelectorAll('.effort-popover [data-effort]').length,
      note: document.querySelector('.effort-popover .popover-note')?.textContent.trim() || '',
    })`),
  );
  check(
    "the effort is a submenu of the model picker, with a back arrow and the levels",
    effortMenu.open && effortMenu.back && effortMenu.options >= 2,
    `${effortMenu.options} options — ${effortMenu.note}`,
  );
  await cdp.eval(`document.dispatchEvent(new KeyboardEvent('keydown', {key:'Escape'}))`);
  await sleep(400);

  console.log("\n== the pinned models ==");
  const pinnedModels = JSON.parse(
    await cdp.eval(`(async () => {
      const data = await fetch('/api/models').then(r => r.json());
      const models = data.models || [];
      /* The same model can be served by two providers. It is one model to
         the person, so it is listed once. */
      const byName = new Map();
      for (const model of models) {
        const key = String(model.model || model.display_name || model.id).toLowerCase();
        byName.set(key, (byName.get(key) || 0) + 1);
      }
      const duplicates = [...byName.values()].filter(n => n > 1).length;

      document.querySelector('#chat-model').click();
      await new Promise(r => setTimeout(r, 800));
      const rows = document.querySelectorAll('.model-popover .model-row').length;
      const names = [...document.querySelectorAll('.model-popover .model-row .model-name')]
        .map(e => e.textContent.trim());
      const uniqueNames = new Set(names).size;

      /* Pin the first model and check it comes back in its own group. */
      const first = document.querySelector('.model-popover [data-pin-model]');
      const pinnedId = first?.dataset.pinModel || '';
      first?.click();
      await new Promise(r => setTimeout(r, 1200));
      const groups = [...document.querySelectorAll('.model-popover .model-group-head')]
        .map(e => e.textContent.trim());
      const pinnedRows = document.querySelectorAll('.model-popover .model-group:first-child .model-row').length;

      const settings = await fetch('/api/settings').then(r => r.json());
      const saved = settings.settings?.pinned_models || [];

      /* Unpin it again, so the next run starts where this one did. */
      const unpin = document.querySelector('.model-popover [data-pin-model]');
      unpin?.click();
      await new Promise(r => setTimeout(r, 1200));
      const after = await fetch('/api/settings').then(r => r.json());
      const savedAfter = after.settings?.pinned_models || [];

      return JSON.stringify({
        duplicates, rows, uniqueNames, groups, pinnedRows,
        pinnedId, saved, savedAfter,
      });
    })()`),
  );
  check(
    "the same model served by two providers is listed once",
    pinnedModels.rows === pinnedModels.uniqueNames,
    `${pinnedModels.rows} row(s), ${pinnedModels.uniqueNames} name(s), ${pinnedModels.duplicates} duplicate(s) in the catalogue`,
  );
  check(
    "a pinned model comes back in its own group and is kept in the profile",
    pinnedModels.groups.includes("Pinned") &&
      pinnedModels.pinnedRows >= 1 &&
      pinnedModels.saved.includes(pinnedModels.pinnedId) &&
      !pinnedModels.savedAfter.includes(pinnedModels.pinnedId),
    JSON.stringify({ groups: pinnedModels.groups, saved: pinnedModels.saved, after: pinnedModels.savedAfter }),
  );
  await cdp.eval(`document.dispatchEvent(new KeyboardEvent('keydown', {key:'Escape'}))`);
  await sleep(400);

  console.log("\n== the effort follows the model ==");
  const follows = JSON.parse(
    await cdp.eval(`(async () => {
      const data = await fetch('/api/models').then(r => r.json());
      const models = data.models || [];
      const withLevels = models.find(m => (m.effort_levels || []).length);
      const without = models.find(m => !(m.effort_levels || []).length);
      if (!withLevels || !without) return JSON.stringify({ error: 'not enough models' });
      const original = { selected: data.selected || '', effort: data.effort || null };
      const originalModel = models.find(m => m.id === original.selected);

      /* Choose the model that takes an effort. */
      document.querySelector('#chat-model').click();
      await new Promise(r => setTimeout(r, 800));
      const first = [...document.querySelectorAll('.model-popover [data-model-id]')]
        .find(b => b.dataset.modelId === withLevels.id);
      if (!first) return JSON.stringify({ error: 'the model is not in the picker' });
      first.click();
      await new Promise(r => setTimeout(r, 1400));
      const named = document.querySelector('#chat-model-label')?.textContent || '';

      /* Give it an effort level, from the submenu of the picker. */
      document.querySelector('#chat-model').click();
      await new Promise(r => setTimeout(r, 800));
      document.querySelector('#model-effort').click();
      await new Promise(r => setTimeout(r, 800));
      const level = [...document.querySelectorAll('.effort-popover [data-effort]')]
        .find(b => b.dataset.effort === withLevels.effort_levels[withLevels.effort_levels.length - 1]);
      if (!level) return JSON.stringify({ error: 'the effort level is not in the menu' });
      level.click();
      await new Promise(r => setTimeout(r, 1400));
      const withEffort = document.querySelector('#chat-model-label')?.textContent || '';

      /* Now choose a model that takes no effort: the level goes, and the
         answer says so rather than dropping it in silence. */
      document.querySelector('#chat-model').click();
      await new Promise(r => setTimeout(r, 800));
      const second = [...document.querySelectorAll('.model-popover [data-model-id]')]
        .find(b => b.dataset.modelId === without.id);
      if (!second) return JSON.stringify({ error: 'the other model is not in the picker' });
      second.click();
      await new Promise(r => setTimeout(r, 1600));
      const after = document.querySelector('#chat-model-label')?.textContent || '';
      const toast = [...document.querySelectorAll('#toasts .toast')]
        .map(t => t.textContent).join(' | ');

      /* Put the model back, so the next run starts where this one did. A
         model the provider cannot serve would fail every later message. */
      document.querySelector('#chat-model').click();
      await new Promise(r => setTimeout(r, 800));
      const back = [...document.querySelectorAll('.model-popover [data-model-id]')]
        .find(b => b.dataset.modelId === original.selected);
      if (back) back.click();
      await new Promise(r => setTimeout(r, 1400));
      const restored = document.querySelector('#chat-model-label')?.textContent || '';

      return JSON.stringify({
        withName: withLevels.display_name,
        withoutName: without.display_name,
        originalName: originalModel ? originalModel.display_name : '',
        level: withLevels.effort_levels[withLevels.effort_levels.length - 1],
        named, withEffort, after, toast, restored,
      });
    })()`),
  );
  check(
    "choosing a model names it in the composer, and an effort the new model does not take is reset with a notice",
    !follows.error &&
      follows.named.includes(follows.withName) &&
      follows.withEffort.includes(follows.level) &&
      follows.after.includes(follows.withoutName) &&
      !follows.after.includes(follows.level) &&
      /does not accept the effort level/.test(follows.toast) &&
      (!follows.originalName || follows.restored.includes(follows.originalName)),
    JSON.stringify(follows),
  );

  console.log("\n== the board ==");
  await cdp.eval(`document.querySelector('[data-view="board"]').click()`);
  await sleep(1600);
  const board = JSON.parse(
    await cdp.eval(`(async () => {
      /* The card is made through the interface, so the whole path is tried:
         the row at the foot of a list, the API and the board that comes
         back. */
      const newCard = document.querySelector('[data-board-new-title]');
      if (!newCard) return JSON.stringify({ error: 'no add-card row' });
      newCard.value = 'Smoke test card';
      document.querySelector('[data-board-new-add]').click();
      await new Promise(r => setTimeout(r, 1600));

      const card = document.querySelector('[data-board-card]');
      if (!card) return JSON.stringify({ error: 'no card on the board' });
      const id = card.dataset.boardCard;
      const cardTitle = card.querySelector('strong')?.textContent || '';
      card.click();
      await new Promise(r => setTimeout(r, 900));

      const body = document.querySelector('#modal-body');
      /* The headings are shown in capitals, and innerText carries the
         rendered form, so the text is compared in lower case. */
      const text = (body?.innerText || '').toLowerCase();
      const panel = {
        title: document.querySelector('#modal-title')?.textContent || '',
        column: !!document.querySelector('[data-board-column]'),
        commentBox: !!document.querySelector('[data-board-comment-input]'),
        waitsFor: text.includes('waits for'),
        task: text.includes('task'),
        history: text.includes('history'),
      };

      /* A comment is posted through the interface. */
      const input = document.querySelector('[data-board-comment-input]');
      if (input) {
        input.value = 'A note from the smoke test';
        document.querySelector('[data-board-comment-send]').click();
        await new Promise(r => setTimeout(r, 1400));
      }
      const posted = (document.querySelector('#modal-body')?.innerText || '').includes(
        'A note from the smoke test',
      );

      document.querySelector('#modal-close')?.click();
      /* The card is taken off the board again, so the next run starts with
         the board it found. */
      await fetch('/api/board/cards/remove', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ id }),
      });

      return JSON.stringify({ id, cardTitle, panel, posted });
    })()`),
  );
  check(
    "a card can be made on the board",
    !board.error && board.cardTitle === "Smoke test card",
    board.error || board.cardTitle,
  );
  check(
    "a card opens with its column, its dependencies, its task and its history",
    board.panel &&
      board.panel.column &&
      board.panel.commentBox &&
      board.panel.waitsFor &&
      board.panel.task &&
      board.panel.history,
    JSON.stringify(board.panel),
  );
  check("a comment can be posted on a card", board.posted === true);

  console.log("\n== the camera ==");
  /* The camera is real hardware on this machine, and an automated test has
     no business taking it: a video call in another program would lose the
     camera, and the person would not be there to hold it.

     So the check puts a synthetic camera in front of the app. The page's
     own getUserMedia is replaced with a canvas that draws a moving
     pattern, and the app is driven exactly as it is driven by a person:
     the consent is asked, the session starts, a frame is read and
     validated, and the camera is turned off again. The real camera is
     only opened by a person, in the app, with the consent in front of
     them. */
  const camera = JSON.parse(
    await cdp.eval(`(async () => {
      const button = document.querySelector("#avatar-camera-btn");
      if (!button) return JSON.stringify({ error: "no camera button" });

      /* A synthetic camera: a canvas that draws a moving pattern and
         hands out a stream of it. */
      const canvas = document.createElement("canvas");
      canvas.width = 320;
      canvas.height = 240;
      const context = canvas.getContext("2d");
      let tick = 0;
      const paint = () => {
        tick += 1;
        context.fillStyle = "#204080";
        context.fillRect(0, 0, canvas.width, canvas.height);
        context.fillStyle = "#f0c040";
        context.fillRect((tick * 7) % canvas.width, 80, 60, 60);
        context.fillStyle = "#ffffff";
        context.font = "16px sans-serif";
        context.fillText("synthetic camera", 12, 24);
      };
      paint();
      const painter = setInterval(paint, 100);
      const fakeStream = canvas.captureStream(30);

      const realGetUserMedia = navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices);
      const realEnumerate = navigator.mediaDevices.enumerateDevices.bind(navigator.mediaDevices);
      /* The shell only lets the webview open the camera while the gate is
         open, and the webview asks for the hardware before the capture
         session exists. The gate has to be open first, or the real camera
         would be refused. The synthetic camera records what the gate said
         at the moment it was asked for. */
      let gateAtRequest = null;
      navigator.mediaDevices.getUserMedia = async (constraints) => {
        if (constraints && constraints.video) {
          gateAtRequest = await fetch("/api/hardware")
            .then((r) => r.json())
            .catch(() => null);
          return fakeStream;
        }
        return realGetUserMedia(constraints);
      };
      navigator.mediaDevices.enumerateDevices = async () => {
        const devices = await realEnumerate();
        /* A camera that has not been opened has no id of its own, so the
           synthetic camera is always offered with one. */
        const usable = devices.filter((d) => d.kind !== "videoinput" || d.deviceId);
        return [
          ...usable,
          {
            kind: "videoinput",
            deviceId: "synthetic-camera",
            label: "Synthetic camera",
            groupId: "synthetic",
          },
        ];
      };

      try {
        /* The sessions that exist before this run, so the frames of this
           camera can be told apart from the frames an earlier run left
           behind. */
        const sessionsBefore = await fetch("/api/vision/capture")
          .then((r) => r.json())
          .then((s) => (s.sessions || []).map((x) => x.id));

        /* The consent is asked in the app's own dialog. */
        button.click();
        await new Promise(r => setTimeout(r, 900));
        const dialog = document.querySelector("#modal-backdrop");
        if (!dialog || dialog.hidden) {
          return JSON.stringify({ error: "no consent dialog" });
        }
        const consentText = dialog.textContent || "";
        document.querySelector("#ask-yes")?.click();

        /* The app's answer is on screen for a few seconds, so it is read
           while it is there. */
        const toasts = new Set();
        const indicator = document.querySelector("#camera-indicator");
        let on = { hidden: indicator ? indicator.hidden : null, text: "" };
        for (let i = 0; i < 30; i++) {
          await new Promise(r => setTimeout(r, 200));
          for (const t of document.querySelectorAll("#toasts .toast")) {
            toasts.add(t.textContent);
          }
          on = {
            hidden: indicator ? indicator.hidden : null,
            text: indicator ? indicator.textContent : "",
          };
          if (on.hidden === false) break;
        }

        /* The app reads a frame from the camera a second after it is
           turned on, so the check waits for the count to move.

           Only the session this run started is counted. Earlier runs
           leave sessions behind, and counting their frames too would
           make the wait finish before this camera had read anything. */
        let frames = 0;
        let status = { devices: [] };
        for (let i = 0; i < 25; i++) {
          status = await fetch("/api/vision/capture").then((r) => r.json());
          const sessions = (status.sessions || []).filter(
            (s) => !sessionsBefore.includes(s.id),
          );
          frames = sessions.reduce((sum, s) => sum + (s.frames_captured || 0), 0);
          if (frames > 0) break;
          await new Promise((r) => setTimeout(r, 400));
        }


        /* The frame that rides along with a message is shown above the
           composer, so the person can see it and take it off. */
        const attachment = document.querySelector("#composer-attachments");
        const attachmentText = document.querySelector("#camera-attachment-text");
        const attached = attachment && !attachment.hidden;

        /* The camera is closed again, and the light goes out with it. */
        button.click();
        await new Promise(r => setTimeout(r, 2000));
        const after = await fetch("/api/vision/capture").then(r => r.json());
        const still = (after.sessions || []).some(s => s.state === "active");

        return JSON.stringify({
          devices: status.devices || [],
          frames,
          on,
          still,
          attached,
          attachmentText: attachmentText ? attachmentText.textContent : "",
          consentText,
          gateAtRequest,
          toasts: [...toasts],
        });
      } finally {
        clearInterval(painter);
        navigator.mediaDevices.getUserMedia = realGetUserMedia;
        navigator.mediaDevices.enumerateDevices = realEnumerate;
      }
    })()`),
  );

  check(
    "the camera is asked for in the app's own dialog",
    !camera.error,
    camera.error || "the dialog was shown",
  );
  /* The consent has to say where the frames go, so the person can answer
     the question the consent is about. */
  check(
    "the consent names where the frames go",
    /stay on this machine|are sent to|goes to|is sent to/i.test(camera.consentText || ""),
    (camera.consentText || "").slice(0, 160),
  );
  check(
    "the camera is on and the face is looking",
    camera.on && camera.on.hidden === false && /camera is on/i.test(camera.on.text || ""),
    JSON.stringify(camera.on),
  );
  check(
    "a frame is really read from the camera",
    camera.frames >= 1,
    `frames=${camera.frames}`,
  );
  check(
    "the frame that will be sent is shown above the composer",
    camera.attached === true,
    camera.attachmentText || "the attachment was not shown",
  );
  check(
    "the camera is off again when the person turns it off",
    camera.still === false,
    `still capturing=${camera.still}`,
  );
  /* The shell refuses the webview's own request unless the person has
     already agreed in the app. The gate has to be open before the
     hardware is asked for, or the real camera would never open. */
  check(
    "the camera gate is open before the hardware is asked for",
    camera.gateAtRequest && camera.gateAtRequest.camera === true,
    JSON.stringify(camera.gateAtRequest),
  );

  console.log("\n== the console, again ==");
  const laterErrors = cdp.events
    .filter((e) => e.method === "Runtime.consoleAPICalled" && e.params.type === "error")
    .map((e) => e.params.args.map((a) => a.value ?? a.description ?? a.type).join(" "));
  const laterExceptions = cdp.events
    .filter((e) => e.method === "Runtime.exceptionThrown")
    .map(
      (e) =>
        e.params.exceptionDetails.exception?.description || e.params.exceptionDetails.text,
    );
  check(
    "nothing threw while the test was driving the interface",
    laterErrors.length === 0 && laterExceptions.length === 0,
    [...laterErrors, ...laterExceptions].join(" | "),
  );

  if (SHOT_DIR) {
    fs.mkdirSync(SHOT_DIR, { recursive: true });
    const shot = await cdp.send("Page.captureScreenshot", { format: "png" });
    const file = path.join(SHOT_DIR, "ui-smoke.png");
    fs.writeFileSync(file, Buffer.from(shot.data, "base64"));
    console.log(`\nscreenshot: ${file}`);
  }

  /* The test leaves the conversations it opened behind, and a run of the
     checks leaves a pile of them in the person's rail. The conversations
     that were there before the run are the person's, and they are left
     alone; the ones the run made are taken away again. */
  const leftBehind = await cdp.eval(`fetch('/api/sessions').then(r => r.json()).then(d => JSON.stringify((d.sessions || []).map(s => s.id)))`);
  const made = JSON.parse(leftBehind).filter((id) => !sessionsBefore.has(id));
  for (const id of made) {
    await cdp.eval(`fetch('/api/sessions/${id}', {method:'DELETE'}).then(r => r.ok)`);
  }
  console.log(
    `\ncleaned up ${made.length} conversation(s) the test opened; ` +
      `${sessionsBefore.size} of the person's own were left alone`,
  );

  /* The explorer test bound a workspace of its own. It is taken away again,
     and the workspaces the person had are left alone. */
  if (added?.workspace?.id) {
    await cdp.eval(
      `fetch('/api/settings/workspaces/remove', {method:'POST', headers:{'Content-Type':'application/json'}, body: JSON.stringify({id:${JSON.stringify(added.workspace.id)}})})` +
        `.then(r => r.ok)`,
    );
  }
  const workspacesAfter = JSON.parse(
    await cdp.eval(`fetch('/api/settings').then(r => r.json()).then(d => JSON.stringify((d.settings?.workspaces || []).map(w => w.id)))`),
  );
  const leftWorkspaces = workspacesAfter.filter((id) => !workspacesBefore.includes(id));
  check(
    "the explorer test left no workspace behind",
    leftWorkspaces.length === 0,
    `${workspacesBefore.length} of the person's own were left alone`,
  );
  try {
    fs.rmSync(explorerFolder, { recursive: true, force: true });
  } catch {
    /* A folder the system will not let go of is not a failure of the app. */
  }

  const failed = checks.filter((entry) => !entry.ok);
  console.log(
    `\n${checks.length - failed.length}/${checks.length} checks passed` +
      (failed.length ? `, ${failed.length} FAILED` : ""),
  );
  if (failed.length) {
    console.log("failed checks:");
    for (const entry of failed) console.log(`  - ${entry.name} ${entry.detail}`);
  }

  ws.close();
  process.exit(failed.length ? 1 : 0);
})().catch((error) => {
  console.error(`SMOKE FAILED: ${error.message}`);
  process.exit(1);
});
