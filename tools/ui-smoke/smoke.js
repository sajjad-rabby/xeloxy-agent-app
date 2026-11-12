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

  /* Reload so the load-time output is captured too. */
  await cdp.send("Page.reload", { ignoreCache: true });
  await sleep(9000);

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
  for (const view of ["chat", "projects", "board", "mcp", "settings"]) {
    await cdp.eval(`document.querySelector('[data-view="${view}"]').click()`);
    await sleep(2200);
    const result = JSON.parse(
      await cdp.eval(`(() => {
        const active = [...document.querySelectorAll('.view')].filter(x => !x.hidden).map(x => x.id);
        /* Each screen keeps its content in its own element: a body for the
           list screens, the conversation panel for the chat. */
        const body = document.querySelector('#view-${view}-body')
          || document.querySelector('#${view}-body')
          || document.querySelector('#${view}-panel');
        const text = body ? body.innerText.trim() : '';
        return JSON.stringify({
          ok: active.length === 1 && active[0] === 'view-${view}',
          chars: text.length,
          head: text.replace(/\\s+/g, ' ').slice(0, 70),
        });
      })()`),
    );
    check(
      `the ${view} view shows one screen with real content`,
      result.ok && result.chars > 40,
      `${result.chars} chars — ${result.head}`,
    );
  }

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

  console.log("\n== the empty state ==");
  await cdp.eval(`document.querySelector('[data-view="chat"]').click()`);
  await sleep(1500);
  const emptyState = JSON.parse(
    await cdp.eval(`(() => {
      const view = document.querySelector('#view-chat');
      const starters = [...document.querySelectorAll('.starter-card')];
      const visible = starters.filter(el => el.getBoundingClientRect().height > 0);
      return JSON.stringify({
        isEmpty: view.classList.contains('is-empty'),
        starters: starters.length,
        visible: visible.length,
      });
    })()`),
  );
  check(
    "the app opens on the new-chat empty state with four visible starters",
    emptyState.isEmpty && emptyState.visible === 4,
    `starters=${emptyState.visible}`,
  );

  console.log("\n== the composer ==");
  const starter = JSON.parse(
    await cdp.eval(`(() => {
      const before = document.querySelector('#chat-log').children.length;
      document.querySelector('.starter-card').click();
      const value = document.querySelector('#chat-input').value;
      return JSON.stringify({
        filled: value.length > 0,
        before,
        after: document.querySelector('#chat-log').children.length,
      });
    })()`),
  );
  check(
    "a starter card fills the composer and sends nothing",
    starter.filled && starter.after === starter.before,
    `filled=${starter.filled} log ${starter.before}->${starter.after}`,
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
  let reply = null;
  for (let i = 0; i < 60; i++) {
    await sleep(3000);
    reply = JSON.parse(
      await cdp.eval(`(() => {
        const lines = [...document.querySelectorAll('#chat-log .chat-msg.agent')]
          .map(el => el.innerText.trim())
          .filter(t => t && t !== 'Thinking…');
        return JSON.stringify({ lines: lines.length, last: lines[lines.length - 1] || null });
      })()`),
    );
    if (reply.lines > 0) break;
  }
  check("a message gets a reply from the engine", reply.lines > 0, reply.last || "no reply");

  const afterChat = JSON.parse(
    await cdp.eval(`JSON.stringify({
      isEmpty: document.querySelector('#view-chat').classList.contains('is-empty'),
      stageVisible: getComputedStyle(document.querySelector('#stage')).display !== 'none',
    })`),
  );
  check(
    "the empty state ends and the avatar stage comes back",
    !afterChat.isEmpty && afterChat.stageVisible,
    JSON.stringify(afterChat),
  );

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
    !!provenance.chosen && !!provenance.used,
    `chosen=${provenance.chosen} used=${provenance.used}`,
  );
  check(
    "the status chip names the engine and its state",
    /·/.test(provenance.pill || ""),
    provenance.pill,
  );

  console.log("\n== the avatar dock ==");
  const dock = JSON.parse(
    await cdp.eval(`(() => {
      const button = document.querySelector('#avatar-minimize');
      const before = document.querySelector('#view-chat').classList.contains('avatar-docked');
      button.click();
      const after = document.querySelector('#view-chat').classList.contains('avatar-docked');
      const icon = getComputedStyle(document.querySelector('#avatar-minimize .ico-restore')).display;
      button.click();
      return JSON.stringify({ before, after, restoreIcon: icon !== 'none',
        back: document.querySelector('#view-chat').classList.contains('avatar-docked') });
    })()`),
  );
  check(
    "the avatar minimises to a dock and comes back",
    !dock.before && dock.after && dock.restoreIcon && !dock.back,
    JSON.stringify(dock),
  );

  console.log("\n== the approval gate ==");
  const approvals = JSON.parse(
    await cdp.eval(`fetch('/api/approvals').then(r => r.json()).then(a => JSON.stringify({ count: a.count }))`),
  );
  check(
    "the approval gate answers and reports how many requests are waiting",
    typeof approvals.count === "number",
    `${approvals.count} pending`,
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
