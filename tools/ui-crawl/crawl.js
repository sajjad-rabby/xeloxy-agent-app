#!/usr/bin/env node
// XELOXY UI crawler.
//
// It walks every screen of the running app and reports the controls that
// do not work. A button that is enabled but does nothing, a disabled
// control with no reason the person can read, a control with no name, a
// duplicate id, a native dialog the app cannot style: each of those is a
// small lie the interface tells, and each of them is invisible in a
// screenshot.
//
// Usage:
//   node tools/ui-crawl/crawl.js [--port 9222] [--out docs/ui-crawl.json]
//                                [--no-click] [--allow-destructive]
//
// The desktop shell must be running with the remote debugging port open:
//
//   $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222"
//   $env:XELOXY_HOME = "E:\XELOXY-Rust\profile-wpc"
//   & "target\release\xeloxy-desktop.exe"
//
// The crawler reads the interface and clicks the controls. It does not
// write to the profile on purpose: the controls that would (delete, stop,
// revoke, reset, add a server, start an engine run) are listed and
// skipped unless --allow-destructive is given, and the profile the
// crawler runs against should be a throwaway one.
//
// It exits 0 when nothing is wrong and 1 when something is, so it can be
// run before every UI commit.

const fs = require("fs");
const path = require("path");

const args = process.argv.slice(2);
const argValue = (name, fallback) => {
  const index = args.indexOf(name);
  return index >= 0 && args[index + 1] ? args[index + 1] : fallback;
};

const CDP_PORT = argValue("--port", process.env.XELOXY_CDP_PORT || "9222");
const CDP_LIST = `http://127.0.0.1:${CDP_PORT}/json`;
const OUT = argValue("--out", "");
const ONLY = argValue("--only", "");
const DO_CLICK = !args.includes("--no-click");
const ALLOW_DESTRUCTIVE = args.includes("--allow-destructive");

/* How long the crawl waits for the app to answer a click, and how long
   it waits for a screen to show itself. Both are short, because the
   crawl does this a few hundred times. */
const SETTLE_MS = 350;
const SHOW_MS = 450;

/* Controls that would change the profile are listed and not clicked. */
const DESTRUCTIVE =
  /delete|remove|sign out|log out|reset|uninstall|revoke|stop|clear|wipe|erase|disconnect|forget/i;

/* Actions that would write to the profile or start something long, named
   by the action the interface dispatches. The smoke test covers each of
   these routes with its own cleanup; the crawl only asks whether a
   control answers. */
const SKIP_ACTIONS = {
  send: "starts an engine run, not clicked",
  stop: "stops an engine run, not clicked",
  wpick: "opens the native folder picker, not clicked",
  camok: "turns the camera on, not clicked",
  speak: "speaks through the voice engine, not clicked",
  ms: "adds an MCP server to the profile, not clicked",
  wcreate: "creates a workspace, not clicked",
  dok: "deletes a conversation, not clicked",
  migapply: "imports skills into the profile, not clicked",
  tg: "changes a saved preference, not clicked",
  locknow: "locks the profile, not clicked",
  passwordsave: "changes the password, not clicked",
  profileswitch: "restarts the app on another profile, not clicked",
  profilenew: "makes a new profile, not clicked",
  exportprofile: "writes an export file, not clicked",
  deleteprofileconfirm: "removes the profile, not clicked",
};

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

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
    /* A native dialog (prompt, confirm, alert) blocks the page until it is
       answered, and it cannot be styled. The crawler answers every one of
       them with "no", so the crawl carries on, and records that the app
       opened one. */
    this.dialogs = [];
    /* The file choosers the app asked for. */
    this.choosers = [];
    ws.addEventListener("message", (event) => {
      const message = JSON.parse(event.data);
      if (message.id && this.pending.has(message.id)) {
        const { resolve, reject } = this.pending.get(message.id);
        this.pending.delete(message.id);
        if (message.error) reject(new Error(JSON.stringify(message.error)));
        else resolve(message.result);
      } else if (message.method) {
        this.events.push(message);
        if (message.method === "Page.javascriptDialogOpening") {
          this.dialogs.push({
            type: message.params.type,
            message: message.params.message,
            url: message.params.url,
          });
          this.send("Page.handleJavaScriptDialog", { accept: false }).catch(() => {});
        }
        if (message.method === "Page.fileChooserOpened") {
          this.choosers.push({
            mode: message.params.mode,
            backendNodeId: message.params.backendNodeId,
          });
        }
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
      }, 180000);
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
          result.exceptionDetails.exception?.description ||
            result.exceptionDetails.text,
        )}`,
      );
    }
    return result.result.value;
  }
}

/* ------------------------------------------------------------------ */
/* The page-side crawler                                               */
/* ------------------------------------------------------------------ */

/* The whole crawl runs inside the page, because the app is a module and
   its functions are not reachable from outside. The page is asked for
   one screen at a time and answers with what it found.

   The interface redraws the whole root on every state change, so no
   element reference is held across a click: the scope and the controls
   are looked up again by selector each time. */
const CRAWL_SCREEN = `
(async (spec) => {
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));

  /* The fetch calls are watched so that a control that talks to the
     backend is seen to have done something. The background poll is
     measured first, so a poll that happens to land inside the click
     window is not mistaken for an answer. */
  if (!window.__crawl) {
    window.__crawl = { fetches: [], errors: [], toastsShown: 0 };
    const realFetch = window.fetch;
    window.fetch = function (input, init) {
      try {
        const url = String(input && input.url ? input.url : input);
        const method = String(
          (init && init.method) || (input && input.method) || "GET",
        ).toUpperCase();
        window.__crawl.fetches.push(method + " " + url);
      } catch (e) {}
      return realFetch.apply(this, arguments);
    };
    const realOpen = XMLHttpRequest.prototype.open;
    XMLHttpRequest.prototype.open = function (method, url, ...rest) {
      try {
        window.__crawl.fetches.push(String(method).toUpperCase() + " " + String(url));
      } catch (e) {}
      return realOpen.call(this, method, url, ...rest);
    };
    /* Every toast that appears counts once, even when it repeats the
       words of the one before it. */
    const root = document.getElementById("root");
    if (root) {
      new MutationObserver((records) => {
        for (const record of records) {
          for (const node of record.addedNodes) {
            if (node.nodeType !== 1) continue;
            if (node.classList && node.classList.contains("tst")) {
              window.__crawl.toastsShown += 1;
            } else if (node.querySelector && node.querySelector(".tst")) {
              window.__crawl.toastsShown += 1;
            }
          }
        }
      }).observe(root, { childList: true, subtree: true });
    }
    window.addEventListener("error", (e) => window.__crawl.errors.push(String(e.message)));
    window.addEventListener("unhandledrejection", (e) =>
      window.__crawl.errors.push(String(e.reason && e.reason.message ? e.reason.message : e.reason)),
    );
  }

  /* The background poll, measured over the same window as a click. */
  const isBackground = (entry) => entry === "GET /api/sessions";
  const idleStart = window.__crawl.fetches.length;
  await wait(600);
  const idleUrls = window.__crawl.fetches.slice(idleStart);

  const scopeSelector = spec.selector;
  const scope = () => document.querySelector(scopeSelector);

  /* One way to close a popover or a modal that a previous click left
     open, so the next navigation is not swallowed by it. */
  const closeLayers = async () => {
    if (document.querySelector(".ov")) {
      document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
      await wait(150);
    }
    if (document.querySelector(".pop")) {
      document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
      await wait(120);
    }
  };

  const showView = async (view) => {
    const item = document.querySelector('aside.sd [data-a="nav"][data-v="' + view + '"]');
    if (item) item.click();
    await wait(spec.show || 450);
  };
  /* The settings are not in the rail: they open from the account menu at
     the foot of it. */
  const showSettings = async () => {
    const acct = document.querySelector('[data-a="acct"]');
    if (acct) acct.click();
    await wait(250);
    const sub2 = document.querySelector('[data-a="sub2"]');
    if (sub2) sub2.click();
    await wait(spec.show || 450);
  };
  const showTab = async (tab) => {
    const button = document.querySelector('nav.sd [data-a="sub"][data-v="' + tab + '"]');
    if (button) button.click();
    await wait(spec.show || 450);
  };
  const showChat = async () => {
    const row = document.querySelector('[data-a="chat"]');
    if (row) row.click();
    await wait(spec.show || 450);
  };

  /* A screen is not ready when it is shown: the data behind it is still
     coming, and a screen that is measured while it is empty looks like a
     screen with nothing on it. So the crawl waits for the screen to have
     something on it. */
  const waitForScreen = async () => {
    for (let i = 0; i < 40; i++) {
      const node = scope();
      if (node && (node.innerText || "").replace(/\\s+/g, " ").trim().length > 0) return;
      await wait(150);
    }
  };

  /* One way to get back to the screen being crawled, used before the crawl
     and after every click. */
  const open = async () => {
    await closeLayers();
    if (spec.settings) {
      await showSettings();
      if (spec.tab && spec.tab !== "home") await showTab(spec.tab);
    } else if (spec.chat) {
      await showChat();
    } else if (spec.view) {
      await showView(spec.view);
    }
    await waitForScreen();
  };

  const visible = (node) => {
    if (!node) return false;
    if (node.hidden) return false;
    if (node.getAttribute("aria-hidden") === "true") return false;
    const style = window.getComputedStyle(node);
    if (style.display === "none" || style.visibility === "hidden") return false;
    return node.getClientRects().length > 0;
  };

  /* The name a person reads, and the name a screen reader reads. A
     control inside a label takes the label's text, and a control the
     label points at takes it too. */
  const nameOf = (node) => {
    const aria = node.getAttribute("aria-label");
    if (aria && aria.trim()) return aria.trim();
    const labelledBy = node.getAttribute("aria-labelledby");
    if (labelledBy && labelledBy.trim()) {
      const named = document.getElementById(labelledBy.trim());
      if (named) {
        const namedText = (named.textContent || "").replace(/\\s+/g, " ").trim();
        if (namedText) return namedText.slice(0, 80);
      }
    }
    const title = node.getAttribute("title");
    if (title && title.trim()) return title.trim();
    const text = (node.textContent || "").replace(/\\s+/g, " ").trim();
    if (text) return text.slice(0, 80);
    const value = node.getAttribute("value");
    if (value && value.trim()) return value.trim();
    const placeholder = node.getAttribute("placeholder");
    if (placeholder && placeholder.trim()) return placeholder.trim();
    const label = node.closest && node.closest("label");
    if (label) {
      const labelText = (label.textContent || "").replace(/\\s+/g, " ").trim();
      if (labelText) return labelText.slice(0, 80);
    }
    const forId = node.getAttribute("id");
    if (forId) {
      const other = document.querySelector('label[for="' + forId + '"]');
      if (other) {
        const otherText = (other.textContent || "").replace(/\\s+/g, " ").trim();
        if (otherText) return otherText.slice(0, 80);
      }
    }
    return "";
  };

  /* A disabled control has to say why, in a way the person can read. */
  const reasonOf = (node) => {
    const title = node.getAttribute("title");
    if (title && title.trim()) return title.trim();
    const described = node.getAttribute("aria-describedby");
    if (described) {
      const text = described
        .split(/\\s+/)
        .map((id) => document.getElementById(id))
        .filter(Boolean)
        .map((el) => (el.textContent || "").replace(/\\s+/g, " ").trim())
        .filter(Boolean)
        .join(" ");
      if (text) return text;
    }
    const data = node.getAttribute("data-reason");
    if (data && data.trim()) return data.trim();
    /* A note next to the control counts, when it is on screen. */
    let parent = node.parentElement;
    for (let depth = 0; parent && depth < 3; depth++, parent = parent.parentElement) {
      const note = parent.querySelector(".section-note, .hint, .disabled-reason, .mu.sm");
      if (note && visible(note)) {
        const text = (note.textContent || "").replace(/\\s+/g, " ").trim();
        if (text) return text;
      }
    }
    return "";
  };

  /* The shape of the screen, so a control that changes some other part
     of it is seen to have done something. */
  const shape = (node) => {
    if (!node) return "";
    const text = (node.innerText || "").replace(/\\s+/g, " ").trim();
    return text.length + "|" + text.slice(0, 400);
  };

  /* The state of every control on the screen, so a control that changes
     only itself (a switch, a chosen chip) is seen to have done
     something too. */
  const fingerprint = (node) => {
    if (!node) return "";
    const parts = [];
    for (const control of node.querySelectorAll("button,input,select,textarea,[role]")) {
      parts.push(
        [
          control.getAttribute("data-a") || "",
          control.getAttribute("data-v") || "",
          control.className || "",
          control.getAttribute("aria-checked") || "",
          control.getAttribute("aria-pressed") || "",
          control.disabled ? "1" : "0",
          control.value === undefined ? "" : String(control.value),
        ].join(":"),
      );
    }
    return parts.join("|");
  };

  const snapshot = () => {
    const node = scope();
    const active = document.activeElement;
    const on = document.querySelector('aside.sd [data-a="nav"].on');
    return {
      toasts: [...document.querySelectorAll(".tst")]
        .map((t) => (t.textContent || "").trim())
        .join("|"),
      toastsShown: window.__crawl.toastsShown,
      modal: !!document.querySelector(".ov"),
      pop: !!document.querySelector(".pop"),
      view: on ? on.dataset.v : document.querySelector(".set") ? "settings" : "",
      focus: active
        ? active.id || active.getAttribute("data-a") || active.tagName.toLowerCase()
        : "",
      text: shape(node),
      controls: fingerprint(node),
    };
  };

  const differs = (a, b) => Object.keys(a).some((key) => a[key] !== b[key]);

  const SELECTOR =
    'button, a[href], input, select, textarea, [role="button"], [onclick]';

  const collectFor = (selector) => {
    const node = document.querySelector(selector);
    return node ? [...node.querySelectorAll(SELECTOR)] : [];
  };

  /* The live twin of a control that was redrawn, found by the action and
     the value the interface gives it. */
  const locate = (node) => {
    const action = node.getAttribute("data-a");
    const value = node.getAttribute("data-v");
    if (!action || value === null) return null;
    return document.querySelector('[data-a="' + action + '"][data-v="' + value + '"]');
  };

  const found = [];
  const dialogScopes = [];
  const trace = [];

  const crawlScope = async (scopeSel, label, cap) => {
    let index = 0;
    /* The screen is opened before the controls are collected. Collecting
       first would report the controls of the screen that was open before,
       under the name of this one. */
    await open();
    let controls = collectFor(scopeSel);

    while (index < cap) {
      if (spec.trace) {
        trace.push({
          label,
          index,
          controls: controls.length,
          present: !!document.querySelector(scopeSel),
        });
      }
      if (index >= controls.length) {
        if (scopeSel !== scopeSelector) break;
        await open();
        controls = collectFor(scopeSel);
        if (spec.trace) {
          trace.push({ label, step: "after open", controls: controls.length });
        }
        if (index >= controls.length) break;
      }
      const node = controls[index];
      index += 1;
      if (!node || !node.isConnected) continue;

      const name = nameOf(node);
      const disabled =
        node.disabled === true || node.getAttribute("aria-disabled") === "true";
      const shown = visible(node);
      const action = node.getAttribute("data-a") || "";
      const entry = {
        scope: label,
        tag: node.tagName.toLowerCase(),
        id: node.id || "",
        action,
        name,
        disabled,
        visible: shown,
        reason: disabled ? reasonOf(node) : "",
        responded: null,
        skipped: null,
      };

      if (!shown) {
        found.push(entry);
        continue;
      }
      if (!name) {
        entry.skipped = "no name";
        found.push(entry);
        continue;
      }
      if (disabled) {
        entry.skipped = entry.reason
          ? "disabled with a reason"
          : "disabled with no reason";
        found.push(entry);
        continue;
      }
      if (!spec.click) {
        entry.skipped = "not clicked";
        found.push(entry);
        continue;
      }
      /* The pattern is rebuilt inside the page, so the flags have to be
         given again: without the case-insensitive one, a button named
         "Disconnect" would not match "disconnect" and would be clicked. */
      if (new RegExp(spec.destructive, "i").test(name) && !spec.allowDestructive) {
        entry.skipped = "destructive, not clicked";
        found.push(entry);
        continue;
      }
      if (spec.skipActions[action] && !spec.allowDestructive) {
        entry.skipped = spec.skipActions[action];
        found.push(entry);
        continue;
      }
      if (node.tagName === "INPUT" && node.type === "file") {
        entry.skipped = "opens a file picker, not clicked";
        found.push(entry);
        continue;
      }
      /* A field that takes words or a choice is not an action: clicking
         it only puts the caret in it, and a caret is not something the
         interface promised. */
      if (
        node.tagName === "TEXTAREA" ||
        node.tagName === "SELECT" ||
        (node.tagName === "INPUT" &&
          !["checkbox", "radio", "button", "submit", "reset", "range"].includes(
            node.type,
          ))
      ) {
        entry.skipped = "takes words or a choice, not an action";
        found.push(entry);
        continue;
      }
      /* A radio that is already chosen does nothing when it is clicked,
         and that is what a radio is for. So does the tab of the screen
         that is already open. */
      if (
        (node.getAttribute("role") === "radio" ||
          (node.tagName === "INPUT" && node.type === "radio")) &&
        (node.getAttribute("aria-checked") === "true" || node.checked)
      ) {
        entry.skipped = "already chosen";
        found.push(entry);
        continue;
      }
      if (node.getAttribute("aria-current") === "page") {
        entry.skipped = "the screen that is already open";
        found.push(entry);
        continue;
      }
      /* A pressed toggle (a filter chip that is on) does nothing when it
         is clicked again, and that is what a toggle is for. */
      if (node.getAttribute("aria-pressed") === "true") {
        entry.skipped = "already chosen";
        found.push(entry);
        continue;
      }

      const before = snapshot();
      const fetchStart = window.__crawl.fetches.length;
      /* A switch remembers what it was, so it can be put back. The crawl
         must not leave the profile different from how it found it. */
      const wasChecked = node.getAttribute("aria-checked");
      const wasPressed = node.getAttribute("aria-pressed");
      try {
        node.click();
      } catch (err) {
        entry.skipped =
          "the click threw: " + String(err && err.message ? err.message : err);
        found.push(entry);
        continue;
      }
      await wait(spec.settle || 350);

      const after = snapshot();
      const newUrls = window.__crawl.fetches
        .slice(fetchStart)
        .filter((entry_) => !idleUrls.includes(entry_) && !isBackground(entry_));
      entry.responded = differs(before, after) || newUrls.length > 0;

      /* A dialog that opened is crawled too: most of the questions the
         app asks live in one. The overlay is closed afterwards, so the
         screen behind it is measured on its own again. */
      if (document.querySelector(".ov")) {
        const modalLabel = "dialog:" + name;
        if (!dialogScopes.includes(modalLabel)) {
          dialogScopes.push(modalLabel);
          await crawlScope(".ov .md", modalLabel, 40);
        }
        const close = document.querySelector('.ov [data-a="mx"]');
        if (close) close.click();
        else document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
        await wait(250);
      }

      /* The screen is put back the way it was, so one control cannot
         change what the next one is measured against, and the controls
         are read again because the screen may have redrawn itself. */
      await open();
      controls = collectFor(scopeSel);

      /* A switch that was turned by the click is put back, so the crawl
         leaves the profile the way it found it. */
      if (wasChecked !== null || wasPressed !== null) {
        const live = locate(node);
        if (live) {
          const nowChecked = live.getAttribute("aria-checked");
          const nowPressed = live.getAttribute("aria-pressed");
          if (
            (wasChecked !== null && nowChecked !== wasChecked) ||
            (wasPressed !== null && nowPressed !== wasPressed)
          ) {
            live.click();
            await wait(250);
          }
        }
      }

      found.push(entry);
    }
  };

  await crawlScope(scopeSelector, spec.label, 120);

  return {
    screen: spec.label,
    controls: found,
    errors: window.__crawl.errors.slice(),
    trace,
  };
})
`;

/* ------------------------------------------------------------------ */

(async () => {
  const page = await findPage();
  console.log("XELOXY UI crawler");
  console.log(`target: ${page.url}`);

  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    ws.addEventListener("open", resolve);
    ws.addEventListener("error", reject);
  });
  const cdp = new Cdp(ws);
  await cdp.send("Runtime.enable");
  await cdp.send("Page.enable");
  /* A file picker opens a window outside the app and blocks the page
     until it is answered, which would hang the crawl. The chooser is
     intercepted instead: the app asks for the file, the page carries
     on, and the crawl records that a picker was opened. */
  await cdp.send("Page.setInterceptFileChooserDialog", { enabled: true });

  /* The crawl runs against the real app, so the page is opened at the
     app's own address without the development fixtures. The tools can
     then be run in any order: a page left in fixture mode by the visual
     comparison does not change what the crawl sees. */
  const appUrl = new URL(page.url);
  appUrl.search = "";
  await cdp.send("Page.navigate", { url: appUrl.toString() });
  await sleep(9000);
  await cdp.send("Emulation.setDeviceMetricsOverride", {
    width: 1440,
    height: 900,
    deviceScaleFactor: 1,
    mobile: false,
  });
  await sleep(800);

  /* The profile gate is a lock screen, so the crawler signs in the same
     way a person does. */
  const gateUp = await cdp.eval(`!!document.querySelector('#gate-form')`);
  if (gateUp) {
    const password = process.env.XELOXY_SMOKE_PASSWORD || "";
    if (!password) {
      console.log(
        "  [WARN] the profile gate is up and XELOXY_SMOKE_PASSWORD is not set; " +
          "the crawl runs behind the gate",
      );
    } else {
      await cdp.eval(`(() => {
        const field = document.querySelector('#gate-password');
        field.value = ${JSON.stringify(password)};
        field.dispatchEvent(new Event('input', {bubbles:true}));
        const submit = document.querySelector('#gate-form button[type="submit"]');
        if (submit) submit.click();
        return true;
      })()`);
      await sleep(2500);
    }
  }

  /* The conversations that are already in the rail are the person's. They
     are remembered so that the crawl can take away only the ones it made. */
  const sessionsBefore = new Set(
    JSON.parse(
      await cdp.eval(
        `fetch('/api/sessions').then(r => r.json()).then(d => JSON.stringify((d.sessions || []).map(s => s.id)))`,
      ),
    ),
  );

  /* The connected providers are the person's too. The crawl must not
     change them, so they are remembered and checked afterwards: a control
     that quietly drops a provider is a finding, not a side effect. */
  const providersBefore = new Set(
    JSON.parse(
      await cdp.eval(
        `fetch('/api/providers').then(r => r.json()).then(d => JSON.stringify((d.providers || []).filter(p => p.connected).map(p => p.definition.id)))`,
      ),
    ),
  );

  /* The app is ready when the shell is on screen. */
  await cdp.eval(`(async () => {
    for (let i = 0; i < 80; i++) {
      if (document.querySelector('main.main')) return true;
      await new Promise(r => setTimeout(r, 250));
    }
    return false;
  })()`);
  await sleep(1000);

  /* The screens are read from the interface, not written down here, so a
     new screen is crawled as soon as it is added. */
  const views = await cdp.eval(`JSON.stringify(
    [...document.querySelectorAll('aside.sd [data-a="nav"][data-v]')].map((n) => n.dataset.v)
  )`);
  const viewList = JSON.parse(views || "[]");

  const screens = [];
  for (const view of viewList) {
    screens.push({
      label: view,
      view,
      selector: "main.main",
    });
  }

  /* The chat screen is crawled when a conversation exists to open. */
  const hasChat = await cdp.eval(`!!document.querySelector('[data-a="chat"]')`);
  if (hasChat) {
    screens.push({ label: "chat", chat: true, selector: "main.main" });
  }

  /* The settings are a set of screens behind the account menu, so each
     one is crawled on its own. The hub itself is reached by opening the
     settings; the pages are reached from its navigation. */
  await cdp.eval(`(async () => {
    const acct = document.querySelector('[data-a="acct"]');
    if (acct) acct.click();
    await new Promise(r => setTimeout(r, 300));
    const sub2 = document.querySelector('[data-a="sub2"]');
    if (sub2) sub2.click();
    await new Promise(r => setTimeout(r, 600));
    return true;
  })()`);
  const tabs = await cdp.eval(`JSON.stringify(
    [...new Set([...document.querySelectorAll('nav.sd [data-a="sub"][data-v]')].map((n) => n.dataset.v))]
  )`);
  const tabList = JSON.parse(tabs || "[]");

  /* The settings replace the whole shell, so the app is opened again
     before the main screens are crawled. Without this the nav items are
     not on screen and every main screen comes back empty. */
  await cdp.eval(`(async () => {
    const back = document.querySelector('nav.sd [data-a="nav"][data-v="new"]');
    if (back) back.click();
    await new Promise(r => setTimeout(r, 600));
    return true;
  })()`);

  screens.push({ label: "settings/home", settings: true, tab: "home", selector: ".set .sc" });
  for (const tab of tabList) {
    screens.push({
      label: `settings/${tab}`,
      settings: true,
      tab,
      selector: ".set .sc",
    });
  }

  const report = { screens: [], problems: [] };
  /* The native dialogs that a control was paired with, so they are not
     reported twice. */
  const pairedDialogs = new Set();

  for (const screen of screens) {
    if (ONLY && screen.label !== ONLY) continue;
    const dialogsBefore = cdp.dialogs.length;
    let result;
    try {
      result = await cdp.eval(
        `(${CRAWL_SCREEN})(${JSON.stringify({
          ...screen,
          click: DO_CLICK,
          trace: process.env.CRAWL_TRACE === "1",
          settle: SETTLE_MS,
          show: SHOW_MS,
          destructive: DESTRUCTIVE.source,
          skipActions: SKIP_ACTIONS,
          allowDestructive: ALLOW_DESTRUCTIVE,
        })})`,
      );
    } catch (err) {
      /* A screen that hangs is a finding of its own: the crawl carries on
         with the next one. */
      const detail = err && err.message ? err.message : String(err);
      report.problems.push({ kind: "screen-hung", screen: screen.label, detail });
      console.log(`\n== ${screen.label} ==`);
      console.log(`  [FAIL] the screen did not answer — ${detail}`);
      continue;
    }
    if (result.error) {
      report.problems.push({ kind: "screen", screen: screen.label, detail: result.error });
      console.log(`\n== ${screen.label} ==`);
      console.log(`  [FAIL] the screen was not found — ${result.error}`);
      continue;
    }

    const shown = result.controls.filter((c) => c.visible);
    const dead = shown.filter((c) => c.responded === false);
    const unnamed = shown.filter((c) => !c.name);
    const noReason = shown.filter((c) => c.disabled && !c.reason);
    const skipped = shown.filter((c) => c.skipped);

    /* A native dialog is an answer of its own: the control opened a
       question. The dialogs came in the order the controls were clicked,
       so they are paired with the controls that did nothing, in that
       order. */
    const dialogsHere = cdp.dialogs.slice(dialogsBefore);
    for (let i = 0; i < dialogsHere.length && i < dead.length; i++) {
      dead[i].openedDialog = dialogsHere[i];
      pairedDialogs.add(dialogsHere[i]);
    }

    console.log(`\n== ${screen.label} ==`);
    console.log(
      `  ${shown.length} controls on screen, ${dead.length} did nothing, ` +
        `${unnamed.length} had no name, ${noReason.length} were disabled with no reason`,
    );
    for (const control of dead) {
      const where = control.tag + (control.id ? "#" + control.id : "");
      const scope = control.scope !== screen.label ? ` (in ${control.scope})` : "";
      if (control.openedDialog) {
        console.log(
          `  [FAIL] opens a native ${control.openedDialog.type} — ${control.name} (${where})${scope}: ${control.openedDialog.message}`,
        );
        report.problems.push({
          kind: "native-dialog",
          screen: screen.label,
          detail: `${control.name} (${where})${scope} opens a native ${control.openedDialog.type}: ${control.openedDialog.message}`,
        });
        continue;
      }
      console.log(`  [FAIL] does nothing — ${control.name} (${where})${scope}`);
      report.problems.push({
        kind: "dead-control",
        screen: screen.label,
        detail: `${control.name} (${where})${scope}`,
      });
    }
    for (const control of unnamed) {
      console.log(`  [FAIL] has no name — ${control.tag}${control.id ? "#" + control.id : ""}`);
      report.problems.push({
        kind: "unnamed-control",
        screen: screen.label,
        detail: `${control.tag}${control.id ? "#" + control.id : ""}`,
      });
    }
    for (const control of noReason) {
      console.log(`  [FAIL] disabled with no reason — ${control.name}`);
      report.problems.push({
        kind: "disabled-without-reason",
        screen: screen.label,
        detail: control.name,
      });
    }
    for (const control of skipped) {
      console.log(`  [SKIP] ${control.skipped} — ${control.name}`);
    }
    for (const error of result.errors) {
      console.log(`  [FAIL] the page threw — ${error}`);
      report.problems.push({ kind: "page-error", screen: screen.label, detail: error });
    }

    report.screens.push({
      label: screen.label,
      controls: result.controls.length,
      onScreen: shown.length,
      dead: dead.length,
      unnamed: unnamed.length,
      disabledWithoutReason: noReason.length,
    });

    if (process.env.CRAWL_TRACE === "1" && result.trace) {
      for (const step of result.trace) {
        console.log(`  [trace] ${JSON.stringify(step)}`);
      }
    }
  }

  /* The ids have to be unique, or a control that names one of them finds
     the wrong one. */
  const duplicateIds = await cdp.eval(`(() => {
    const seen = new Map();
    for (const node of document.querySelectorAll("[id]")) {
      seen.set(node.id, (seen.get(node.id) || 0) + 1);
    }
    return JSON.stringify([...seen.entries()].filter(([, n]) => n > 1));
  })()`);
  const duplicates = JSON.parse(duplicateIds || "[]");
  if (duplicates.length) {
    console.log("\n== the ids ==");
    for (const [id, count] of duplicates) {
      console.log(`  [FAIL] the id "${id}" is used ${count} times`);
      report.problems.push({ kind: "duplicate-id", screen: "document", detail: id });
    }
  }

  /* A native dialog is the interface asking a question the app cannot
     style. The ones that no control is paired with are reported here. */
  const unpaired = cdp.dialogs.filter((dialog) => !pairedDialogs.has(dialog));
  if (unpaired.length) {
    console.log("\n== the native dialogs ==");
    for (const dialog of unpaired) {
      console.log(`  [FAIL] a native ${dialog.type} — ${dialog.message}`);
      report.problems.push({
        kind: "native-dialog",
        screen: "document",
        detail: `${dialog.type}: ${dialog.message}`,
      });
    }
  }

  console.log("");

  /* The conversations the crawl opened are taken away again. The ones that
     were there before it are the person's and are left alone. */
  const leftBehind = await cdp.eval(
    `fetch('/api/sessions').then(r => r.json()).then(d => JSON.stringify((d.sessions || []).map(s => s.id)))`,
  );
  const made = JSON.parse(leftBehind).filter((id) => !sessionsBefore.has(id));
  for (const id of made) {
    await cdp.eval(`fetch('/api/sessions/${id}', {method:'DELETE'}).then(r => r.ok)`);
  }
  console.log(
    `cleaned up ${made.length} conversation(s) the crawl opened; ` +
      `${sessionsBefore.size} of the person's own were left alone`,
  );

  /* The providers are checked the same way. A provider that was connected
     before the crawl and is not connected now was dropped by a control the
     crawl clicked, and that is reported rather than left to be noticed
     later. */
  const providersAfter = new Set(
    JSON.parse(
      await cdp.eval(
        `fetch('/api/providers').then(r => r.json()).then(d => JSON.stringify((d.providers || []).filter(p => p.connected).map(p => p.definition.id)))`,
      ),
    ),
  );
  const dropped = [...providersBefore].filter((id) => !providersAfter.has(id));
  if (dropped.length) {
    console.log(
      `  [FAIL] the crawl dropped ${dropped.length} connected provider(s): ${dropped.join(", ")}`,
    );
    report.problems.push({
      kind: "provider-dropped",
      screen: "document",
      detail: dropped.join(", "),
    });
  } else {
    console.log(
      `${providersBefore.size} connected provider(s) were left as they were found`,
    );
  }

  console.log("");
  if (report.problems.length === 0) {
    console.log(`nothing is wrong: ${report.screens.length} screens crawled`);
  } else {
    console.log(`${report.problems.length} problems found`);
  }

  if (OUT) {
    const target = path.resolve(OUT);
    fs.mkdirSync(path.dirname(target), { recursive: true });
    fs.writeFileSync(target, JSON.stringify(report, null, 2));
    console.log(`report written to ${OUT}`);
  }

  process.exit(report.problems.length === 0 ? 0 : 1);
})().catch((err) => {
  console.error(`the crawl failed: ${err && err.message ? err.message : err}`);
  process.exit(2);
});
