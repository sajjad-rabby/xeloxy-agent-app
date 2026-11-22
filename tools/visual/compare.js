#!/usr/bin/env node
// XELOXY visual comparison.
//
// It captures the reference prototype and the running app at the same
// viewport, screen by screen, and compares them pixel by pixel.
//
// The screen is read in three bands:
//   - the sidebar, which the P1 overrides rebuilt, so it may differ by the
//     budget recorded in tools/visual/deviations.json;
//   - the main area, which must stay within the tolerance;
//   - the avatar panel, which is excluded: the app shows the real nano-cube
//     face there and the reference shows a placeholder.
//
// Usage:
//   node tools/visual/compare.js [--port 9222] [--out docs/visual]
//                                [--tolerance 0.05] [--no-capture]
//
// The desktop shell must be running with the remote debugging port open:
//
//   $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222"
//   $env:XELOXY_HOME = "E:\XELOXY-Rust\profile-wpc"
//   $env:XELOXY_FIXTURES = "1"
//   & "target\release\xeloxy-desktop.exe"
//
// The app is captured in fixture mode (?fixtures=1), which the backend
// only serves when the fixtures switch is on. A capture without it would
// compare the person's own data against the reference's sample data and
// every screen would differ. The switch is separate from the development
// interface, so the release build can show the sample data while it still
// refuses to read the source tree.
//
// It exits 0 when every screen is within tolerance and 1 when one is
// not, so it can be run before every UI commit.

const fs = require("fs");
const http = require("http");
const path = require("path");

const args = process.argv.slice(2);
const argValue = (name, fallback) => {
  const index = args.indexOf(name);
  return index >= 0 && args[index + 1] ? args[index + 1] : fallback;
};

const CDP_PORT = argValue("--port", process.env.XELOXY_CDP_PORT || "9222");
const CDP_LIST = `http://127.0.0.1:${CDP_PORT}/json`;
const OUT = argValue("--out", "docs/visual");
const TOLERANCE = Number(argValue("--tolerance", "0.05"));
const DO_CAPTURE = !args.includes("--no-capture");
const WIDTH = Number(argValue("--width", "1440"));
const HEIGHT = Number(argValue("--height", "900"));
/* The avatar panel starts here; the real face is not the placeholder. */
const EXCLUDE_FROM_X = Number(argValue("--exclude-from-x", "1080"));
/* The sidebar was rebuilt by the P1 overrides, so it may differ from the
   reference by the budget the deviations file records. */
const DEVIATIONS = path.resolve(
  argValue("--deviations", "tools/visual/deviations.json"),
);
const REFERENCE = path.resolve(
  argValue(
    "--reference",
    "docs/ui-reference/XELOXY_UI_REFERENCE.html",
  ),
);
/* An approved baseline of app screenshots. When set, the app is compared
   against these instead of the immutable reference prototype, so a
   deliberate design refinement can be regression-tested. */
const BASELINE_DIR = args.includes("--baseline-dir")
  ? path.resolve(argValue("--baseline-dir", ""))
  : null;

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/* The screens, in the order the reference puts them in. Each entry names
   the script that brings the screen up; the same script drives the
   reference and the app, because the app copied the reference's actions. */
const SCREENS = [
  ["new", `document.querySelector('[data-a="nav"][data-v="new"]')?.click()`],
  ["dash", `document.querySelector('[data-a="nav"][data-v="dash"]')?.click()`],
  ["auto", `document.querySelector('[data-a="nav"][data-v="auto"]')?.click()`],
  ["board", `document.querySelector('[data-a="nav"][data-v="board"]')?.click()`],
  ["skills", `document.querySelector('[data-a="nav"][data-v="skills"]')?.click()`],
  ["tools", `document.querySelector('[data-a="nav"][data-v="tools"]')?.click()`],
  ["chat", `document.querySelector('[data-a="chat"]')?.click()`],
  [
    "settings",
    `document.querySelector('[data-a="acct"]')?.click(); setTimeout(() => document.querySelector('[data-a="sub2"]')?.click(), 200)`,
  ],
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

/* Put the pointer where it hovers nothing.
   The pointer keeps the place it was left in, and a row under it takes its
   hover colour. A capture then depends on where the mouse happened to be,
   and the comparison fails for a reason that has nothing to do with the
   code. The bottom edge of the window is empty on every screen, so the
   pointer is put there before each shot. */
async function parkPointer(cdp) {
  await cdp.send("Input.dispatchMouseEvent", {
    type: "mouseMoved",
    x: Math.round(WIDTH / 2),
    y: HEIGHT - 6,
  });
  await sleep(250);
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
          result.exceptionDetails.exception?.description ||
            result.exceptionDetails.text,
        )}`,
      );
    }
    return result.result.value;
  }

  async shot() {
    const data = await this.send("Page.captureScreenshot", { format: "png" });
    return Buffer.from(data.data, "base64");
  }
}

/* The comparison runs inside the page: the browser already knows how to
   decode a PNG, and a canvas gives the pixels back. */
const COMPARE = `
(async (spec) => {
  const load = (dataUrl) =>
    new Promise((resolve, reject) => {
      const image = new Image();
      image.onload = () => resolve(image);
      image.onerror = () => reject(new Error("the image did not load"));
      image.src = dataUrl;
    });

  const [left, right] = await Promise.all([load(spec.a), load(spec.b)]);
  if (left.width !== right.width || left.height !== right.height) {
    return { error: "size mismatch: " + left.width + "x" + left.height + " vs " + right.width + "x" + right.height };
  }

  const canvasA = document.createElement("canvas");
  canvasA.width = left.width;
  canvasA.height = left.height;
  const canvasB = document.createElement("canvas");
  canvasB.width = right.width;
  canvasB.height = right.height;
  const contextA = canvasA.getContext("2d");
  const contextB = canvasB.getContext("2d");
  contextA.drawImage(left, 0, 0);
  contextB.drawImage(right, 0, 0);
  const pixelsA = contextA.getImageData(0, 0, left.width, left.height).data;
  const pixelsB = contextB.getImageData(0, 0, right.width, right.height).data;

  const diff = document.createElement("canvas");
  diff.width = left.width;
  diff.height = left.height;
  const contextDiff = diff.getContext("2d");
  const out = contextDiff.createImageData(left.width, left.height);

  let total = 0;
  let changed = 0;
  let totalBody = 0;
  let changedBody = 0;
  let totalMain = 0;
  let changedMain = 0;
  let totalSide = 0;
  let changedSide = 0;
  let totalAvatar = 0;
  let changedAvatar = 0;
  let worst = 0;
  let worstAt = "";

  for (let y = 0; y < left.height; y++) {
    for (let x = 0; x < left.width; x++) {
      const i = (y * left.width + x) * 4;
      const delta =
        Math.abs(pixelsA[i] - pixelsB[i]) +
        Math.abs(pixelsA[i + 1] - pixelsB[i + 1]) +
        Math.abs(pixelsA[i + 2] - pixelsB[i + 2]);
      total++;
      if (x < spec.excludeFromX) totalBody++;
      if (x < spec.sidebarX) totalSide++;
      else if (x < spec.excludeFromX) totalMain++;
      else totalAvatar++;
      const o = i;
      if (delta > 24) {
        changed++;
        if (x < spec.excludeFromX) changedBody++;
        if (x < spec.sidebarX) changedSide++;
        else if (x < spec.excludeFromX) changedMain++;
        else changedAvatar++;
        if (delta > worst) {
          worst = delta;
          worstAt = x + "," + y;
        }
        out.data[o] = 255;
        out.data[o + 1] = 0;
        out.data[o + 2] = 0;
        out.data[o + 3] = 255;
      } else {
        const grey = Math.max(0, 255 - ((pixelsA[i] + pixelsA[i + 1] + pixelsA[i + 2]) / 3 / 3));
        out.data[o] = grey;
        out.data[o + 1] = grey;
        out.data[o + 2] = grey;
        out.data[o + 3] = 255;
      }
    }
  }

  const pct = total ? (100 * changed) / total : 0;
  const pctBody = totalBody ? (100 * changedBody) / totalBody : 0;
  const pctMain = totalMain ? (100 * changedMain) / totalMain : 0;
  const pctSide = totalSide ? (100 * changedSide) / totalSide : 0;
  return {
    width: left.width,
    height: left.height,
    changed,
    total,
    pct: Math.round(pct * 1000) / 1000,
    changedBody,
    totalBody,
    pctBody: Math.round(pctBody * 1000) / 1000,
    changedMain,
    totalMain,
    pctMain: Math.round(pctMain * 1000) / 1000,
    changedSide,
    totalSide,
    pctSide: Math.round(pctSide * 1000) / 1000,
    changedAvatar,
    totalAvatar,
    worst,
    worstAt,
    diffPng: diff.toDataURL("image/png"),
  };
})
`;

(async () => {
  if (!fs.existsSync(REFERENCE)) {
    console.error(`the reference was not found: ${REFERENCE}`);
    process.exit(2);
  }
  if (!fs.existsSync(DEVIATIONS)) {
    console.error(`the deviations file was not found: ${DEVIATIONS}`);
    console.error("the comparison cannot pass without it");
    process.exit(2);
  }
  const deviations = JSON.parse(fs.readFileSync(DEVIATIONS, "utf8"));
  const SIDEBAR_X = Number(deviations.sidebarX);
  const BUDGET = deviations.sidebarBudget || {};
  const MAIN_BUDGET = deviations.mainBudget || {};
  const missing = SCREENS.map(([name]) => name).filter(
    (name) => typeof BUDGET[name] !== "number",
  );
  if (missing.length) {
    console.error(
      `the deviations file has no sidebar budget for: ${missing.join(", ")}`,
    );
    process.exit(2);
  }

  const page = await findPage();
  console.log("XELOXY visual comparison");
  console.log(`target: ${page.url}`);

  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    ws.addEventListener("open", resolve);
    ws.addEventListener("error", reject);
  });
  const cdp = new Cdp(ws);
  await cdp.send("Runtime.enable");
  await cdp.send("Page.enable");
  await cdp.send("Emulation.setDeviceMetricsOverride", {
    width: WIDTH,
    height: HEIGHT,
    deviceScaleFactor: 1,
    mobile: false,
  });

  const outDir = path.resolve(OUT);
  fs.mkdirSync(path.join(outDir, "reference"), { recursive: true });
  fs.mkdirSync(path.join(outDir, "app"), { recursive: true });
  fs.mkdirSync(path.join(outDir, "diff"), { recursive: true });

  const shots = { reference: {}, app: {} };

  if (DO_CAPTURE) {
    if (BASELINE_DIR) {
      /* Compare against an approved baseline of app screenshots. Only the
         reference side is loaded from disk; the app is captured live below. */
      console.log(`using approved baseline: ${BASELINE_DIR}`);
      for (const [name] of SCREENS) {
        shots.reference[name] = fs
          .readFileSync(path.join(BASELINE_DIR, `${name}.png`))
          .toString("base64");
      }
    } else {
    /* The reference is served over a local HTTP server, because a file
       URL would not run its module script. */
    const root = path.dirname(REFERENCE);
    const server = http.createServer((req, res) => {
      const name = path.basename(new URL(req.url, "http://x").pathname);
      const target = path.join(root, name);
      if (!fs.existsSync(target)) {
        res.writeHead(404).end("not found");
        return;
      }
      res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
      res.end(fs.readFileSync(target));
    });
    await new Promise((resolve) => server.listen(8099, "127.0.0.1", resolve));

    console.log("capturing the reference…");
    await cdp.send("Page.navigate", {
      url: "http://127.0.0.1:8099/" + path.basename(REFERENCE),
    });
    await sleep(4000);
    for (const [name, script] of SCREENS) {
      await cdp.eval(script);
      await sleep(1400);
      await parkPointer(cdp);
      shots.reference[name] = (await cdp.shot()).toString("base64");
      console.log(`  reference/${name}.png`);
    }
    } /* end of reference capture (else branch) */

    console.log("capturing the app…");
    const appUrl = new URL(page.url);
    appUrl.search = "?fixtures=1";
    await cdp.send("Page.navigate", { url: appUrl.toString() });
    await sleep(9000);

    /* The sidebar width is a setting the person can change by dragging the
       separator, and a stray drag on the machine would move it and fail the
       comparison for a reason that has nothing to do with the code. The
       width is put back to the reference's before the capture, so the
       comparison measures the code and not the desk. */
    await cdp.eval(`(async () => {
      await fetch('/api/settings', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ sidebar_width: ${SIDEBAR_X} }),
      });
      return true;
    })()`);
    await cdp.send("Page.navigate", { url: appUrl.toString() });
    await sleep(9000);

    /* The profile gate is a lock screen, so the capture signs in the same
       way a person does. */
    const gateUp = await cdp.eval(`!!document.querySelector('#gate-form')`);
    if (gateUp) {
      const password = process.env.XELOXY_SMOKE_PASSWORD || "";
      if (!password) throw new Error("the gate is up and XELOXY_SMOKE_PASSWORD is not set");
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

    await cdp.eval(`(async () => {
      for (let i = 0; i < 80; i++) {
        if (document.querySelector('main.main')) return true;
        await new Promise(r => setTimeout(r, 250));
      }
      return false;
    })()`);
    await sleep(1500);

    for (const [name, script] of SCREENS) {
      await cdp.eval(script);
      await sleep(1400);
      await parkPointer(cdp);
      shots.app[name] = (await cdp.shot()).toString("base64");
      console.log(`  app/${name}.png`);
    }

    if (typeof server !== "undefined") server.close();
  } else {
    for (const [name] of SCREENS) {
      shots.reference[name] = fs
        .readFileSync(path.join(outDir, "reference", `${name}.png`))
        .toString("base64");
      shots.app[name] = fs
        .readFileSync(path.join(outDir, "app", `${name}.png`))
        .toString("base64");
    }
  }

  for (const [name] of SCREENS) {
    fs.writeFileSync(
      path.join(outDir, "reference", `${name}.png`),
      Buffer.from(shots.reference[name], "base64"),
    );
    fs.writeFileSync(
      path.join(outDir, "app", `${name}.png`),
      Buffer.from(shots.app[name], "base64"),
    );
  }

  console.log("\ncomparing…");
  const rows = [];
  let failures = 0;

  for (const [name] of SCREENS) {
    const result = await cdp.eval(
      `(${COMPARE})(${JSON.stringify({
        a: "data:image/png;base64," + shots.reference[name],
        b: "data:image/png;base64," + shots.app[name],
        excludeFromX: EXCLUDE_FROM_X,
        sidebarX: SIDEBAR_X,
      })})`,
    );

    if (result.error) {
      console.log(`  ${name}: [FAIL] ${result.error}`);
      failures++;
      rows.push({ screen: name, error: result.error });
      continue;
    }

    fs.writeFileSync(
      path.join(outDir, "diff", `${name}.png`),
      Buffer.from(result.diffPng.split(",")[1], "base64"),
    );

    /* The main area must match the reference. The sidebar may differ by the
       budget the deviations file records. */
    /* A screen with a recorded main-area budget is allowed to differ from
       the reference by that much, for a change the directive asked for. All
       other screens stay at the strict tolerance. */
    const mainOk = MAIN_BUDGET[name] !== undefined
      ? result.changedMain <= MAIN_BUDGET[name]
      : result.pctMain <= TOLERANCE;
    const budget = BUDGET[name];
    const sideOk = result.changedSide <= budget;
    const ok = mainOk && sideOk;
    if (!ok) failures++;
    const mainNote =
      result.pctMain > 0
        ? ` (${result.changedMain} px, worst ${result.worst} at ${result.worstAt})`
        : "";
    const sideNote =
      result.changedSide > 0
        ? ` ${result.changedSide}/${budget} px`
        : ` 0/${budget} px`;
    console.log(
      `  ${name}: main ${result.pctMain}%${mainNote} ${mainOk ? "[ok]" : "[FAIL]"} · sidebar${sideNote} ${sideOk ? "[ok]" : "[FAIL]"}`,
    );
    rows.push({
      screen: name,
      pctMain: result.pctMain,
      changedMain: result.changedMain,
      totalMain: result.totalMain,
      pctSide: result.pctSide,
      changedSide: result.changedSide,
      totalSide: result.totalSide,
      sidebarBudget: budget,
      changedAvatar: result.changedAvatar,
      pctBody: result.pctBody,
      changedBody: result.changedBody,
      totalBody: result.totalBody,
      pctOverall: result.pct,
      worst: result.worst,
      worstAt: result.worstAt,
      ok,
    });
  }

  fs.writeFileSync(
    path.join(outDir, "comparison.json"),
    JSON.stringify(
      {
        viewport: `${WIDTH}x${HEIGHT}`,
        tolerance: TOLERANCE,
        excludeFromX: EXCLUDE_FROM_X,
        sidebarX: SIDEBAR_X,
        deviations: path.relative(process.cwd(), DEVIATIONS),
        screens: rows,
      },
      null,
      2,
    ),
  );

  console.log("");
  if (failures === 0) {
    console.log(`every screen is within tolerance: ${SCREENS.length} compared`);
  } else {
    console.log(`${failures} screen(s) are outside the tolerance of ${TOLERANCE}%`);
  }
  console.log(`written to ${outDir}`);

  process.exit(failures === 0 ? 0 : 1);
})().catch((err) => {
  console.error(`the comparison failed: ${err && err.message ? err.message : err}`);
  if (process.env.VISUAL_DEBUG) console.error(err && err.stack);
  process.exit(2);
});
