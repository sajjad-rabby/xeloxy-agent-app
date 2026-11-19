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
// revoke, reset) are listed and skipped unless --allow-destructive is
// given, and the profile the crawler runs against should be a throwaway
// one.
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
   one screen at a time and answers with what it found. */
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
    window.fetch = function (...a) {
      try {
        window.__crawl.fetches.push(String(a[0] && a[0].url ? a[0].url : a[0]));
      } catch (e) {}
      return realFetch.apply(this, a);
    };
    const realOpen = XMLHttpRequest.prototype.open;
    XMLHttpRequest.prototype.open = function (method, url, ...rest) {
      try { window.__crawl.fetches.push(String(url)); } catch (e) {}
      return realOpen.call(this, method, url, ...rest);
    };
    /* Every toast that appears counts once, even when it repeats the
       words of the one before it. */
    const toasts = document.querySelector("#toasts");
    if (toasts) {
      new MutationObserver(() => {
        window.__crawl.toastsShown += 1;
      }).observe(toasts, { childList: true });
    }
    window.addEventListener("error", (e) => window.__crawl.errors.push(String(e.message)));
    window.addEventListener("unhandledrejection", (e) =>
      window.__crawl.errors.push(String(e.reason && e.reason.message ? e.reason.message : e.reason)),
    );
  }

  const showView = async (view) => {
    const item = document.querySelector('.nav-item[data-view="' + view + '"]');
    if (item) item.click();
    await wait(spec.show || 450);
  };
  /* The settings are not in the rail: they open from the profile button at
     the foot of it. */
  const showSettings = async () => {
    const button = document.querySelector("#profile-button");
    if (button) button.click();
    await wait(spec.show || 450);
  };
  const showTab = async (tab) => {
    const button = document.querySelector('[data-settings-tab="' + tab + '"]');
    if (button) button.click();
    await wait(spec.show || 450);
  };

  /* One way to get back to the screen being crawled, used before the crawl
     and after every click. */
  const open = async () => {
    if (spec.settings) await showSettings();
    else if (spec.view) await showView(spec.view);
    if (spec.tab) await showTab(spec.tab);
    await waitForScreen();
  };

  /* A screen is not ready when it is shown: the data behind it is still
     coming, and a screen that is measured while it is empty looks like a
     screen with nothing on it. So the crawl waits for the screen to have
     something on it. */
  let currentScope = null;
  const waitForScreen = async () => {
    if (!currentScope) return;
    for (let i = 0; i < 40; i++) {
      if (
        !currentScope.hidden &&
        (currentScope.innerText || "").replace(/\\s+/g, " ").trim().length > 0
      ) {
        return;
      }
      await wait(150);
    }
  };

  const baseScope = document.querySelector(spec.selector);
  if (!baseScope) return { error: "the screen was not found: " + spec.selector };
  currentScope = baseScope;

  await open();

  /* The list of destructive controls is written down in the script and
     handed over as its source, so it is rebuilt here. */
  const destructive = new RegExp(spec.destructive, "i");

  /* The background poll, measured over the same window as a click. */
  const idleStart = window.__crawl.fetches.length;
  await wait(600);
  const idleUrls = window.__crawl.fetches.slice(idleStart);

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
    /* aria-labelledby points at the element that names this one. */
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
      const note = parent.querySelector(".section-note, .hint, .disabled-reason");
      if (note && visible(note)) {
        const text = (note.textContent || "").replace(/\\s+/g, " ").trim();
        if (text) return text;
      }
    }
    return "";
  };

  /* The shape of the screen, so a control that changes some other part
     of it is seen to have done something. Most controls act on
     something else: the Details button opens a row, the Add button
     writes a note under the sheet. */
  const shape = (scope) => {
    const text = (scope.innerText || "").replace(/\\s+/g, " ").trim();
    return text.length + "|" + text.slice(0, 400);
  };

  const snapshot = (node, scope) => ({
    toasts: [...document.querySelectorAll("#toasts .toast")]
      .map((t) => (t.textContent || "").trim())
      .join("|"),
    toastsShown: window.__crawl.toastsShown,
    modal: !document.querySelector("#modal-backdrop")?.hidden,
    valueModal: !document.querySelector("#value-backdrop")?.hidden,
    view: [...document.querySelectorAll(".view")].find((v) => !v.hidden)?.id || "",
    cls: node.className || "",
    disabled: !!node.disabled,
    expanded: node.getAttribute("aria-expanded"),
    hidden: !!node.hidden,
    value: node.value === undefined ? "" : String(node.value),
    checked: node.checked === undefined ? "" : String(node.checked),
    /* Where the caret is. A control that puts the caret in a field has
       done something, even though the field is a different element. */
    focus: document.activeElement
      ? document.activeElement.id || document.activeElement.tagName.toLowerCase()
      : "",
    /* The screen itself. */
    shape: shape(scope),
  });

  const differs = (a, b) => Object.keys(a).some((key) => a[key] !== b[key]);

  const SELECTOR =
    'button, a[href], input, select, textarea, [role="button"], [onclick]';

  /* The controls are read again after every click. Most screens redraw
     themselves when something is clicked, and a control that was read
     before the redraw is no longer on the page: clicking it would do
     nothing and the crawler would report a control that works. */
  const collect = (scope) => [...scope.querySelectorAll(SELECTOR)];

  const found = [];
  const dialogScopes = [];
  /* The trace says what the crawler saw on each pass, so a screen that
     comes back empty can be found. */
  const trace = [];

  const crawlScope = async (scope, label, cap) => {
    let index = 0;
    let controls = collect(scope);

    while (index < cap) {
      if (spec.trace) {
        trace.push({
          label,
          index,
          controls: controls.length,
          hidden: scope.hidden,
          view: [...document.querySelectorAll(".view")].find((v) => !v.hidden)?.id || "",
        });
      }
      if (index >= controls.length) {
        if (scope !== baseScope) break;
        await open();
        controls = collect(scope);
        if (spec.trace) {
          trace.push({ label, step: "after open", controls: controls.length, hidden: scope.hidden });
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
      if (spec.trace) {
        trace.push({ label, step: "control", name, shown, disabled });
      }
      const entry = {
        scope: label,
        tag: node.tagName.toLowerCase(),
        id: node.id || "",
        type: node.getAttribute("type") || "",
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
      if (destructive.test(name) && !spec.allowDestructive) {
        entry.skipped = "destructive, not clicked";
        found.push(entry);
        continue;
      }
      if (node.tagName === "INPUT" && node.type === "file") {
        entry.skipped = "opens a file picker, not clicked";
        found.push(entry);
        continue;
      }
      /* The folder picker opens the operating system's own folder browser.
         That is a native window that waits for a person, and a crawl that
         opened it would sit there for ever. The smoke test covers the
         route behind it, and a person covers the browser itself. */
      if (node.hasAttribute("data-opens-native-picker")) {
        entry.skipped = "opens the native folder picker, not clicked";
        found.push(entry);
        continue;
      }
      /* The camera is the one control that opens real hardware. The
         smoke test covers it with a synthetic camera, and a person
         covers it with the real one, so the crawl leaves it alone. */
      if (node.id === "avatar-camera-btn") {
        entry.skipped = "opens the camera, not clicked";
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

      const before = snapshot(node, scope);
      const fetchStart = window.__crawl.fetches.length;
      /* A switch remembers what it was, so it can be put back. The crawl
         must not leave the profile different from how it found it. */
      const wasChecked = node.checked === undefined ? null : node.checked;
      try {
        node.click();
      } catch (err) {
        entry.skipped =
          "the click threw: " + String(err && err.message ? err.message : err);
        found.push(entry);
        continue;
      }
      await wait(spec.settle || 350);

      const after = snapshot(node, scope);
      const newUrls = window.__crawl.fetches
        .slice(fetchStart)
        .filter((url) => !idleUrls.includes(url));
      entry.responded = differs(before, after) || newUrls.length > 0;

      /* The value dialog is the topmost layer, so it is dealt with
         first. If the app's own dialog were crawled first, the click
         that opened the value dialog would be measured against a value
         dialog that was already open, and opening it again would look
         like nothing happened. */
      const valueModal = document.querySelector("#value-backdrop");
      if (valueModal && !valueModal.hidden) {
        const valueScope = document.querySelector("#value-body");
        if (valueScope) {
          const modalLabel = "value dialog:" + name;
          if (!dialogScopes.includes(modalLabel)) {
            dialogScopes.push(modalLabel);
            await crawlScope(valueScope, modalLabel, 20);
          }
          document.querySelector("#value-no")?.click();
          await wait(300);
        }
      }

      /* A dialog that opened is crawled too: most of the questions the
         app asks live in one. */
      const modal = document.querySelector("#modal-backdrop");
      if (modal && !modal.hidden) {
        const modalScope = document.querySelector("#modal-body");
        if (modalScope) {
          const modalLabel = "dialog:" + name;
          if (!dialogScopes.includes(modalLabel)) {
            dialogScopes.push(modalLabel);
            await crawlScope(modalScope, modalLabel, 40);
          }
          document.querySelector("#ask-no")?.click();
          if (modal.hidden === false) document.querySelector("#modal-close")?.click();
          await wait(200);
        }
      }

      /* The screen is put back the way it was, so one control cannot
         change what the next one is measured against, and the controls
         are read again because the screen may have redrawn itself. */
      await open();
      controls = collect(scope);

      /* A switch that was turned on by the click is put back, so the
         crawl leaves the profile the way it found it. The switch is
         found again by its id, and the change is announced the way the
         app listens for it. */
      if (wasChecked !== null) {
        const live = node.id ? document.getElementById(node.id) : node;
        if (live && live.checked !== wasChecked) {
          live.checked = wasChecked;
          live.dispatchEvent(new Event("change", { bubbles: true }));
          await wait(150);
        }
      }

      found.push(entry);
    }
  };

  await crawlScope(baseScope, spec.label, 120);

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

  await cdp.send("Page.reload", { ignoreCache: true });
  await sleep(9000);
  await cdp.send("Emulation.setDeviceMetricsOverride", {
    width: 1280,
    height: 820,
    deviceScaleFactor: 1,
    mobile: false,
  });
  await sleep(800);

  /* The profile gate is a lock screen, so the crawler signs in the same
     way a person does. */
  const gateUp = await cdp.eval(`!document.querySelector('#gate')?.hidden`);
  if (gateUp) {
    const password = process.env.XELOXY_SMOKE_PASSWORD || "";
    if (!password) {
      console.log(
        "  [WARN] the profile gate is up and XELOXY_SMOKE_PASSWORD is not set; " +
          "the crawl runs behind the gate",
      );
    } else {
      await cdp.eval(`(() => {
        const field = document.querySelector('#gate-signin-password');
        field.value = ${JSON.stringify(password)};
        field.dispatchEvent(new Event('input', {bubbles:true}));
        document.querySelector('#gate-submit').click();
        return true;
      })()`);
      await sleep(1500);
    }
  }

  /* The conversations that are already in the rail are the person's. They
     are remembered so that the crawl can take away only the ones it made:
     clicking "New session" opens one, and a crawl that leaves a pile of
     them behind is not a read. */
  const sessionsBefore = new Set(
    JSON.parse(
      await cdp.eval(
        `fetch('/api/sessions').then(r => r.json()).then(d => JSON.stringify((d.sessions || []).map(s => s.id)))`,
      ),
    ),
  );

  await cdp.eval(`(async () => {
    for (let i = 0; i < 60; i++) {
      const dashboard = document.querySelector('#view-dashboard');
      if (dashboard && !dashboard.hidden) break;
      await new Promise(r => setTimeout(r, 250));
    }
    return true;
  })()`);
  await sleep(1000);

  /* The screens are read from the interface, not written down here, so a
     new screen is crawled as soon as it is added. */
  const views = await cdp.eval(`JSON.stringify(
    [...document.querySelectorAll('.nav-item[data-view]')].map((n) => n.dataset.view)
  )`);
  const viewList = JSON.parse(views || "[]");

  const screens = [];
  for (const view of viewList) {
    screens.push({
      label: view,
      view,
      selector: `#view-${view}`,
    });
  }

  /* The settings are a set of screens behind a hub, so each one is
     crawled on its own. */
  await cdp.eval(`(async () => {
    const button = document.querySelector('#profile-button');
    if (button) button.click();
    await new Promise(r => setTimeout(r, 900));
    return true;
  })()`);
  const tabs = await cdp.eval(`JSON.stringify(
    [...new Set([...document.querySelectorAll('[data-settings-tab]')].map((n) => n.dataset.settingsTab))]
  )`);
  const tabList = JSON.parse(tabs || "[]");
  for (const tab of tabList) {
    screens.push({
      label: `settings/${tab}`,
      settings: true,
      tab,
      selector: "#view-settings",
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
     style. The app asked in its own dialog for the camera, for the same
     reason, so this is worth naming. The ones that no control is paired
     with are reported here. */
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
  if (report.problems.length === 0) {
    console.log(`nothing is wrong: ${report.screens.length} screens crawled`);
  } else {
    console.log(`${report.problems.length} problems found`);
  }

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
