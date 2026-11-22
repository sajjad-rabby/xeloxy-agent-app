#!/usr/bin/env node
// XELOXY typography and control sizing audit.
//
// It walks every screen of the running app and measures what is actually
// on it: the computed type of every piece of text, and the real box of
// every button, input and control. Nothing is guessed from the
// stylesheet, because the stylesheet says what was asked for and the
// screen says what the person gets.
//
// Usage:
//   node tools/ui-type/measure.js [--port 9222] [--out docs/visual/type-audit.json]
//
// The desktop shell must be running with the remote debugging port open:
//
//   $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222"
//   $env:XELOXY_HOME = "E:\XELOXY-Rust\profile-wpc"
//   & "target\release\xeloxy-desktop.exe"
//
// The tool only reads the interface. It clicks the navigation to reach
// each screen and it never writes to the profile.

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
/* Where the before and after pictures are written. The same walk that
   measures the screens takes the pictures, so the two always show the
   same screen in the same state. */
const SHOTS = argValue("--shots", "");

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
    ws.addEventListener("message", (event) => {
      const message = JSON.parse(event.data);
      if (message.id && this.pending.has(message.id)) {
        const { resolve, reject } = this.pending.get(message.id);
        this.pending.delete(message.id);
        if (message.error) reject(new Error(JSON.stringify(message.error)));
        else resolve(message.result);
      } else if (message.method === "Page.javascriptDialogOpening") {
        /* A native dialog blocks the page until it is answered. The audit
           only reads the interface, so every dialog is answered with no
           and the walk carries on. */
        this.send("Page.handleJavaScriptDialog", { accept: false }).catch(() => {});
      }
    });
  }

  send(method, params = {}, timeoutMs = 60000) {
    const id = ++this.id;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify({ id, method, params }));
      setTimeout(() => {
        if (this.pending.has(id)) {
          this.pending.delete(id);
          reject(new Error(`timeout: ${method}`));
        }
      }, timeoutMs);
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
/* The page-side measurement                                           */
/* ------------------------------------------------------------------ */

/* The measurement runs inside the page, because the app is a module and
   its functions are not reachable from outside. The page is asked for
   one screen at a time and answers with what it found. */
const MEASURE_SCREEN = `
async (spec) => {
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));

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

  const scope = () => document.querySelector(spec.selector);

  const waitForScreen = async () => {
    for (let i = 0; i < 40; i++) {
      const node = scope();
      if (node && (node.innerText || "").replace(/\\s+/g, " ").trim().length > 0) return;
      await wait(150);
    }
  };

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

  await open();

  const visible = (node) => {
    if (!node) return false;
    const style = getComputedStyle(node);
    if (style.display === "none" || style.visibility === "hidden") return false;
    if (Number(style.opacity) === 0) return false;
    const box = node.getBoundingClientRect();
    return box.width > 0 && box.height > 0;
  };

  /* A piece of text is an element that holds a word of its own and is
     not a box that only holds other boxes. */
  const ownText = (node) => {
    let text = "";
    for (const child of node.childNodes) {
      if (child.nodeType === 3) text += child.nodeValue;
    }
    return text.replace(/\\s+/g, " ").trim();
  };

  const roleOf = (node, tag, size, weight) => {
    if (/^H[1-6]$/.test(tag)) return "heading";
    if (tag === "BUTTON" || tag === "A") return "control";
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return "field";
    if (tag === "CODE" || tag === "PRE" || tag === "KBD") return "code";
    if (size <= 11.5) return "micro";
    if (size <= 12.5) return "meta";
    if (size <= 13.5) return "label";
    if (size <= 14.5) return "body";
    if (size <= 16.5) return "lead";
    if (size <= 20.5) return "title";
    return "display";
  };

  const text = [];
  const controls = [];
  const seen = new Set();

  const root = scope() || document.body;
  const all = root.querySelectorAll("*");

  for (const node of all) {
    if (!visible(node)) continue;
    const style = getComputedStyle(node);
    const tag = node.tagName.toUpperCase();
    const box = node.getBoundingClientRect();
    const cls = (node.className && typeof node.className === "string")
      ? node.className.trim().split(/\\s+/).slice(0, 3).join(".")
      : "";

    /* Controls: the real box, the real padding, the real type. */
    if (
      tag === "BUTTON" ||
      tag === "INPUT" ||
      tag === "TEXTAREA" ||
      tag === "SELECT" ||
      node.getAttribute("role") === "switch" ||
      node.getAttribute("role") === "checkbox"
    ) {
      const key = tag + "|" + cls + "|" + Math.round(box.height);
      if (!seen.has(key)) {
        seen.add(key);
        controls.push({
          tag,
          cls,
          role: node.getAttribute("role") || "",
          label: (node.getAttribute("aria-label") || node.innerText || node.value || "")
            .replace(/\\s+/g, " ")
            .trim()
            .slice(0, 48),
          w: Math.round(box.width * 10) / 10,
          h: Math.round(box.height * 10) / 10,
          padT: style.paddingTop,
          padR: style.paddingRight,
          padB: style.paddingBottom,
          padL: style.paddingLeft,
          fs: style.fontSize,
          fw: style.fontWeight,
          radius: style.borderRadius,
        });
      }
      continue;
    }

    /* Text: only an element that holds words of its own. */
    const words = ownText(node);
    if (!words) continue;
    const size = parseFloat(style.fontSize);
    const key = tag + "|" + cls + "|" + style.fontSize + "|" + style.fontWeight;
    if (seen.has(key)) continue;
    seen.add(key);
    text.push({
      tag,
      cls,
      role: roleOf(node, tag, size, style.fontWeight),
      fs: style.fontSize,
      lh: style.lineHeight,
      fw: style.fontWeight,
      ls: style.letterSpacing,
      sample: words.slice(0, 48),
    });
  }

  return JSON.stringify({
    text,
    controls,
    scrollH: root.scrollHeight,
    clientH: root.clientHeight,
  });
}
`;

async function main() {
  console.log("step: finding the page");
  const page = await findPage();
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    ws.addEventListener("open", resolve, { once: true });
    ws.addEventListener("error", reject, { once: true });
  });
  console.log("step: the page is open");
  const cdp = new Cdp(ws);
  await cdp.send("Page.enable");
  await cdp.send("Runtime.enable");
  console.log("step: the protocol is on");

  const appUrl = new URL(page.url);
  /* The page is reloaded so the walk starts from a known screen. A
     beforeunload guard can hold the reload open, so the dialog is
     answered first and the reload is given a short leash. */
  await cdp.send("Page.navigate", { url: appUrl.toString() }, 20000).catch(() => {});
  await sleep(2500);
  console.log("step: the page is reloaded");

  const views = await cdp.eval(`JSON.stringify(
    [...document.querySelectorAll('aside.sd [data-a="nav"][data-v]')].map((n) => n.dataset.v)
  )`);
  const viewList = JSON.parse(views || "[]");

  const screens = [];
  for (const view of viewList) {
    screens.push({ label: view, view, selector: "main.main" });
  }

  const hasChat = await cdp.eval(`!!document.querySelector('[data-a="chat"]')`);
  if (hasChat) {
    screens.push({ label: "chat", chat: true, selector: "main.main" });
  }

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

  await cdp.eval(`(async () => {
    const back = document.querySelector('nav.sd [data-a="nav"][data-v="new"]');
    if (back) back.click();
    await new Promise(r => setTimeout(r, 600));
    return true;
  })()`);

  screens.push({ label: "settings/home", settings: true, tab: "home", selector: ".set .sc" });
  for (const tab of tabList) {
    screens.push({ label: `settings/${tab}`, settings: true, tab, selector: ".set .sc" });
  }

  const report = { screens: [] };

  for (const screen of screens) {
    if (ONLY && screen.label !== ONLY) continue;
    console.log(`step: measuring ${screen.label}`);
    let result;
    try {
      result = await cdp.eval(
        `(${MEASURE_SCREEN})(${JSON.stringify({ ...screen, show: 450 })})`,
      );
    } catch (err) {
      report.screens.push({ label: screen.label, error: String(err.message || err) });
      continue;
    }
    let parsed;
    try {
      parsed = JSON.parse(result);
    } catch {
      report.screens.push({ label: screen.label, error: "the page answered with something unreadable" });
      continue;
    }
    report.screens.push({ label: screen.label, ...parsed });

    if (SHOTS) {
      const shot = await cdp.send("Page.captureScreenshot", { format: "png" });
      const name = `${screen.label.replace(/[\\/:*?"<>|]/g, "-")}.png`;
      const target = path.resolve(SHOTS, name);
      fs.mkdirSync(path.dirname(target), { recursive: true });
      fs.writeFileSync(target, Buffer.from(shot.data, "base64"));
      console.log(`  picture: ${target}`);
    }
  }

  /* The summary: every distinct type size and every distinct control
     height that was found, with how many places use it. */
  const sizes = new Map();
  const heights = new Map();
  for (const screen of report.screens) {
    for (const item of screen.text || []) {
      const key = `${item.fs} / ${item.lh} / ${item.fw}`;
      if (!sizes.has(key)) sizes.set(key, { count: 0, roles: new Set(), sample: item.sample, screens: new Set() });
      const entry = sizes.get(key);
      entry.count += 1;
      entry.roles.add(item.role);
      entry.screens.add(screen.label);
    }
    for (const item of screen.controls || []) {
      const key = `${item.tag}.${item.cls} h=${item.h} fs=${item.fs} r=${item.radius}`;
      if (!heights.has(key)) heights.set(key, { count: 0, sample: item.label, screens: new Set() });
      const entry = heights.get(key);
      entry.count += 1;
      entry.screens.add(screen.label);
    }
  }

  const summary = {
    typeSizes: [...sizes.entries()]
      .map(([key, value]) => ({
        key,
        count: value.count,
        roles: [...value.roles],
        sample: value.sample,
        screens: [...value.screens],
      }))
      .sort((a, b) => b.count - a.count),
    controls: [...heights.entries()]
      .map(([key, value]) => ({
        key,
        count: value.count,
        sample: value.sample,
        screens: [...value.screens],
      }))
      .sort((a, b) => b.count - a.count),
  };

  report.summary = summary;

  console.log("XELOXY typography and control sizing audit");
  console.log(`target: ${appUrl.toString()}`);
  console.log("");
  console.log("== the type sizes that are on the screens ==");
  for (const item of summary.typeSizes) {
    console.log(
      `  ${item.key.padEnd(28)} ${String(item.count).padStart(3)} places  ${item.roles.join(",").padEnd(22)} ${item.sample}`,
    );
  }
  console.log("");
  console.log("== the controls that are on the screens ==");
  for (const item of summary.controls) {
    console.log(`  ${item.key.padEnd(62)} ${String(item.count).padStart(3)} places  ${item.sample}`);
  }

  if (OUT) {
    const target = path.resolve(OUT);
    fs.mkdirSync(path.dirname(target), { recursive: true });
    fs.writeFileSync(target, JSON.stringify(report, null, 2));
    console.log("");
    console.log(`written to ${target}`);
  }
  /* The socket to the browser keeps the process alive on its own, and the
     audit has nothing left to do. */
  process.exit(0);
}

main().catch((err) => {
  console.error(`the audit failed: ${err.message || err}`);
  process.exit(1);
});
