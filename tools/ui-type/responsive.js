#!/usr/bin/env node
// XELOXY responsive geometry check.
//
// The directive asks for the interface to hold together at the window
// sizes people actually use and at the display scaling they actually
// use. This tool puts the running app through those sizes and reports
// what breaks: a page that scrolls sideways, a control that is too
// small to hit, a word that is cut off.
//
// Usage:
//   node tools/ui-type/responsive.js [--port 9222] [--shots docs/screenshots/responsive]
//
// The desktop shell must be running with the remote debugging port open:
//
//   $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222"
//   $env:XELOXY_HOME = "E:\XELOXY-Rust\profile-wpc"
//   & "target\release\xeloxy-desktop.exe"
//
// The tool only reads the interface. It resizes the viewport, walks the
// screens and writes pictures. It never writes to the profile.

const fs = require("fs");
const path = require("path");

const args = process.argv.slice(2);
const argValue = (name, fallback) => {
  const index = args.indexOf(name);
  return index >= 0 && args[index + 1] ? args[index + 1] : fallback;
};

const CDP_PORT = argValue("--port", process.env.XELOXY_CDP_PORT || "9222");
const CDP_LIST = `http://127.0.0.1:${CDP_PORT}/json`;
const SHOTS = argValue("--shots", "");

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/* The window sizes and the display scaling the directive names. */
const SIZES = [
  { label: "1920x1080", width: 1920, height: 1080, scale: 1 },
  { label: "1440x900", width: 1440, height: 900, scale: 1 },
  { label: "1366x768", width: 1366, height: 768, scale: 1 },
  { label: "1280x720", width: 1280, height: 720, scale: 1 },
  { label: "1024x768", width: 1024, height: 768, scale: 1 },
  { label: "800x600", width: 800, height: 600, scale: 1 },
  { label: "640x480", width: 640, height: 480, scale: 1 },
];

const SCALES = [
  { label: "1366x768@100", width: 1366, height: 768, scale: 1 },
  { label: "1366x768@125", width: 1366, height: 768, scale: 1.25 },
  { label: "1366x768@150", width: 1366, height: 768, scale: 1.5 },
];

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
/* The page-side check                                                 */
/* ------------------------------------------------------------------ */
const CHECK_SCREEN = `
async (spec) => {
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));

  const closeLayers = async () => {
    if (document.querySelector(".ov")) {
      document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
      await wait(150);
    }
  };

  /* The settings screen replaces the whole app layout, so the app
     sidebar is not on the page while it is open. The way back is the
     first item in the settings navigation. */
  const leaveSettings = async () => {
    const back = document.querySelector('nav.sd [data-a="nav"][data-v="new"]');
    if (back) back.click();
    await wait(500);
  };

  const showView = async (view) => {
    await leaveSettings();
    const item = document.querySelector('aside.sd [data-a="nav"][data-v="' + view + '"]');
    if (item) item.click();
    await wait(spec.show || 500);
  };
  const showSettings = async () => {
    const acct = document.querySelector('[data-a="acct"]');
    if (acct) acct.click();
    await wait(300);
    const sub2 = document.querySelector('[data-a="sub2"]');
    if (sub2) sub2.click();
    await wait(spec.show || 500);
  };

  await closeLayers();
  if (spec.settings) await showSettings();
  else if (spec.view) await showView(spec.view);
  await wait(300);

  const visible = (node) => {
    if (!node) return false;
    const style = getComputedStyle(node);
    if (style.display === "none" || style.visibility === "hidden") return false;
    if (Number(style.opacity) === 0) return false;
    const box = node.getBoundingClientRect();
    return box.width > 0 && box.height > 0;
  };

  const problems = [];

  /* 0. The walk must have landed on the screen it meant to measure.
        A navigation that quietly does nothing would otherwise report a
        clean screen that was never looked at. */
  const landed = spec.settings
    ? !!document.querySelector(".set")
    : !!document.querySelector('aside.sd [data-a="nav"][data-v="' + spec.view + '"].on');
  if (!landed) {
    problems.push({
      kind: "wrong-screen",
      detail: "the walk did not reach " + (spec.settings ? "the settings screen" : spec.view),
    });
  }

  /* 1. The page itself must not scroll sideways. */
  const doc = document.documentElement;
  if (doc.scrollWidth > window.innerWidth + 1) {
    problems.push({
      kind: "page-overflow-x",
      detail: "the page is " + doc.scrollWidth + "px wide in a " + window.innerWidth + "px window",
    });
  }

  /* 2. A control must be big enough to hit. The floor is the 24px
        minimum target size. A control that is wider than it is tall is
        allowed to be short only when it is a link inside a sentence. */
  const controls = document.querySelectorAll(
    'button, input, select, textarea, [role="switch"], [role="checkbox"], [role="tab"]'
  );
  for (const node of controls) {
    if (!visible(node)) continue;
    const style = getComputedStyle(node);
    if (style.visibility === "hidden") continue;
    const box = node.getBoundingClientRect();
    const label = (node.getAttribute("aria-label") || node.innerText || node.value || "")
      .replace(/\\s+/g, " ").trim().slice(0, 40);
    if (box.height < 23.5) {
      problems.push({
        kind: "small-target",
        detail: (node.tagName + "." + (typeof node.className === "string" ? node.className.trim() : "")).trim() +
          " is " + Math.round(box.height * 10) / 10 + "px tall" + (label ? " (" + label + ")" : ""),
      });
    }
    if (box.width < 23.5) {
      problems.push({
        kind: "small-target",
        detail: (node.tagName + "." + (typeof node.className === "string" ? node.className.trim() : "")).trim() +
          " is " + Math.round(box.width * 10) / 10 + "px wide" + (label ? " (" + label + ")" : ""),
      });
    }
  }

  /* 3. Text must not be cut off. A label that is clipped without an
        ellipsis is a word the person cannot read. */
  const texts = document.querySelectorAll("h1, h2, h3, h4, p, span, div, label, td, th, button, a");
  for (const node of texts) {
    if (!visible(node)) continue;
    const style = getComputedStyle(node);
    if (style.overflow === "visible" && style.textOverflow !== "ellipsis") continue;
    if (style.textOverflow === "ellipsis") continue;
    if (style.whiteSpace === "nowrap" && style.overflow === "hidden") continue;
    if (node.scrollWidth > node.clientWidth + 1 && node.clientWidth > 0) {
      const own = [...node.childNodes]
        .filter((c) => c.nodeType === 3)
        .map((c) => c.nodeValue)
        .join(" ")
        .replace(/\\s+/g, " ").trim();
      if (!own) continue;
      problems.push({
        kind: "clipped-text",
        detail: own.slice(0, 48) + " is cut off (" + node.scrollWidth + "px in " + node.clientWidth + "px)",
      });
    }
  }

  /* 4. The main content must still be on the screen. */
  const main = document.querySelector("main.main") || document.querySelector(".set .sc");
  if (!main || !visible(main)) {
    problems.push({ kind: "no-content", detail: "the main area is not on the screen" });
  }

  return JSON.stringify({
    problems,
    innerWidth: window.innerWidth,
    innerHeight: window.innerHeight,
    docScrollWidth: doc.scrollWidth,
    docScrollHeight: doc.scrollHeight,
    bodyScrollWidth: document.body.scrollWidth,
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
  const cdp = new Cdp(ws);
  await cdp.send("Page.enable");
  await cdp.send("Runtime.enable");
  console.log("step: the protocol is on");

  const appUrl = new URL(page.url);
  await cdp.send("Page.navigate", { url: appUrl.toString() }, 20000).catch(() => {});
  await sleep(2500);

  const screens = [
    { label: "new", view: "new" },
    { label: "dash", view: "dash" },
    { label: "board", view: "board" },
    { label: "settings", settings: true },
  ];

  const report = { sizes: [], scales: [] };
  let failures = 0;

  const runSet = async (set, key) => {
    for (const size of set) {
      console.log(`step: ${size.label}`);
      await cdp.send("Emulation.setDeviceMetricsOverride", {
        width: size.width,
        height: size.height,
        deviceScaleFactor: size.scale,
        mobile: false,
      });
      await sleep(500);

      for (const screen of screens) {
        let result;
        try {
          result = await cdp.eval(
            `(${CHECK_SCREEN})(${JSON.stringify({ ...screen, show: 500 })})`,
          );
        } catch (err) {
          report[key].push({
            size: size.label,
            screen: screen.label,
            error: String(err.message || err),
          });
          failures += 1;
          continue;
        }
        const parsed = JSON.parse(result);
        const entry = {
          size: size.label,
          screen: screen.label,
          innerWidth: parsed.innerWidth,
          innerHeight: parsed.innerHeight,
          docScrollWidth: parsed.docScrollWidth,
          problems: parsed.problems,
        };
        report[key].push(entry);
        if (parsed.problems.length) {
          failures += parsed.problems.length;
          console.log(`  ${screen.label}: ${parsed.problems.length} problem(s)`);
          for (const problem of parsed.problems.slice(0, 6)) {
            console.log(`    - ${problem.kind}: ${problem.detail}`);
          }
        } else {
          console.log(`  ${screen.label}: clean`);
        }

        if (SHOTS) {
          const shot = await cdp.send("Page.captureScreenshot", { format: "png" });
          const name = `${size.label}-${screen.label}.png`;
          const target = path.resolve(SHOTS, name);
          fs.mkdirSync(path.dirname(target), { recursive: true });
          fs.writeFileSync(target, Buffer.from(shot.data, "base64"));
        }
      }
    }
  };

  await runSet(SIZES, "sizes");
  await runSet(SCALES, "scales");

  /* The window goes back to the size it was before the check. */
  await cdp.send("Emulation.clearDeviceMetricsOverride").catch(() => {});
  await sleep(400);

  report.failures = failures;
  console.log("");
  console.log("XELOXY responsive geometry check");
  console.log(`target: ${appUrl.toString()}`);
  console.log(`sizes checked: ${SIZES.length}, scales checked: ${SCALES.length}, screens per size: ${screens.length}`);
  console.log(`problems found: ${failures}`);

  const out = path.resolve("docs/visual/responsive-check.json");
  fs.mkdirSync(path.dirname(out), { recursive: true });
  fs.writeFileSync(out, JSON.stringify(report, null, 2));
  console.log(`written to ${out}`);

  process.exit(failures ? 1 : 0);
}

main().catch((err) => {
  console.error(`the check failed: ${err.message || err}`);
  process.exit(1);
});
