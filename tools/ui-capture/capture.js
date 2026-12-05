#!/usr/bin/env node
// XELOXY screen capture.
//
// It drives the running desktop shell (Tauri WebView2) over the Chrome
// DevTools Protocol and writes one PNG per screen, from the release build,
// with real data.
//
// Usage:
//   node tools/ui-capture/capture.js [--port 9222] [--out docs/screenshots]
//                                  [--only screens|chat|responsive|all]
//
// The desktop shell must be running with the remote debugging port open:
//
//   $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222"
//   $env:XELOXY_HOME = "E:\Xeloxy Agent APP\.local\profiles\profile-capture"
//   & "target\release\xeloxy-desktop.exe"
//
// The script writes one PNG per screen and prints what it wrote. It never
// changes the profile's data: it only looks at the interface. The one
// exception is the conversation screen, which sends a single message when
// `--chat` is given; that one needs a provider that can answer.

const fs = require("fs");
const path = require("path");
const { execFileSync } = require("child_process");

const args = process.argv.slice(2);
const argValue = (name, fallback) => {
  const index = args.indexOf(name);
  return index >= 0 && args[index + 1] ? args[index + 1] : fallback;
};
const hasFlag = (name) => args.includes(name);

const CDP_PORT = argValue("--port", process.env.XELOXY_CDP_PORT || "9222");
const CDP_LIST = `http://127.0.0.1:${CDP_PORT}/json`;
const OUT = argValue("--out", "docs/screenshots");
const ONLY = argValue("--only", "all");
const WINDOW_TITLE = "XELOXY";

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
}

/* The window is resized for real, so the layout is the one the person sees
   at that size and not an emulated one. The client area is measured after
   the resize and the outer window is corrected until the client is the size
   that was asked for. */
function moveWindow(outerWidth, outerHeight) {
  const script = `
$ErrorActionPreference = "Stop"
Add-Type @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public class XeloxyWindow {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int hgt, bool repaint);
}
"@
$found = [IntPtr]::Zero
$cb = [XeloxyWindow+EnumProc]{
  param($h, $l)
  $sb = New-Object System.Text.StringBuilder 512
  [XeloxyWindow]::GetWindowText($h, $sb, 512) | Out-Null
  if ($sb.ToString() -eq "${WINDOW_TITLE}" -and [XeloxyWindow]::IsWindowVisible($h)) {
    $script:found = $h
    return $false
  }
  return $true
}
[XeloxyWindow]::EnumWindows($cb, [IntPtr]::Zero) | Out-Null
if ($found -eq [IntPtr]::Zero) { throw "the XELOXY window was not found" }
# A minimized or maximized window cannot be given a size, so it is put back
# to a normal window first.
if ([XeloxyWindow]::IsIconic($found) -or [XeloxyWindow]::IsZoomed($found)) {
  [XeloxyWindow]::ShowWindow($found, 9) | Out-Null
  Start-Sleep -Milliseconds 400
}
[XeloxyWindow]::MoveWindow($found, 70, 0, ${outerWidth}, ${outerHeight}, $true) | Out-Null
`;
  execFileSync("powershell", ["-NoProfile", "-Command", script], {
    stdio: ["ignore", "pipe", "pipe"],
  });
}

(async () => {
  fs.mkdirSync(OUT, { recursive: true });
  const page = await findPage();
  console.log(`target: ${page.url}`);

  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    ws.addEventListener("open", resolve);
    ws.addEventListener("error", reject);
  });
  const cdp = new Cdp(ws);
  await cdp.send("Runtime.enable");
  await cdp.send("Page.enable");

  const written = [];
  const shot = async (name, clip) => {
    const params = { format: "png" };
    if (clip) params.clip = clip;
    const result = await cdp.send("Page.captureScreenshot", params);
    const file = path.join(OUT, `${name}.png`);
    fs.writeFileSync(file, Buffer.from(result.data, "base64"));
    written.push(file);
    console.log(`  wrote ${file}`);
  };

  /* The local profile gate is a lock screen. The capture signs in the same
     way a person does, so the screens are the ones behind the gate. A
     profile that has never been set up asks for a name first. */
  const gateUp = await cdp.eval(`!!document.querySelector('#gate-form')`);
  if (gateUp) {
    const password = process.env.XELOXY_SMOKE_PASSWORD || "";
    const needsName = await cdp.eval(`!!document.querySelector('#gate-name')`);
    if (needsName && !password) {
      throw new Error(
        "the profile has never been set up and no password was given",
      );
    }
    await cdp.eval(`(() => {
      const name = document.querySelector('#gate-name');
      if (name) {
        name.value = 'XELOXY';
        name.dispatchEvent(new Event('input', {bubbles:true}));
      }
      const field = document.querySelector('#gate-password');
      field.value = ${JSON.stringify(password)};
      field.dispatchEvent(new Event('input', {bubbles:true}));
      const submit = document.querySelector('#gate-form button[type="submit"]');
      if (submit) submit.click();
      return true;
    })()`);
    await sleep(3500);
  }

  /* Wait for the app to finish booting. The shell is the frame that holds
     the sidebar, the view and the avatar panel; the settings screens draw
     their own frame, so the root is what is waited for. */
  const booted = await cdp.eval(`(async () => {
    for (let i = 0; i < 120; i++) {
      const root = document.querySelector('#root');
      if (root && root.children.length && !document.querySelector('#gate-form')) return true;
      await new Promise(r => setTimeout(r, 250));
    }
    return false;
  })()`);
  if (!booted) throw new Error("the app did not boot");
  await sleep(1500);

  /* The shell reaches its screens through the sidebar's nav actions. */
  const view = async (name) => {
    await cdp.eval(
      `document.querySelector('[data-a="nav"][data-v="${name}"]')?.click()`,
    );
    await sleep(2200);
  };

  /* The settings are a hub of cards; every page is opened from it. The hub
     is reached from the account menu, and the action that opens it is
     asynchronous, so the screen is waited for rather than assumed. */
  const settings = async (page) => {
    await cdp.eval(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`);
    await sleep(300);
    await cdp.eval(`document.querySelector('[data-a="acct"]')?.click()`);
    await sleep(800);
    await cdp.eval(`document.querySelector('[data-a="sub2"]')?.click()`);
    for (let attempt = 0; attempt < 25; attempt++) {
      await sleep(400);
      const open = await cdp.eval(
        `!!document.querySelector('[data-a="sub"][data-v="providers"]')`,
      );
      if (open) break;
    }
    await sleep(800);
    if (page && page !== "hub") {
      await cdp.eval(`document.querySelector('[data-a="sub"][data-v="${page}"]')?.click()`);
      await sleep(1600);
    }
  };

  const backToApp = async () => {
    await cdp.eval(`document.querySelector('[data-a="nav"][data-v="new"]')?.click()`);
    await sleep(1200);
  };

  /* The text the screen carries. It is printed next to every capture, so a
     screenshot can be checked without looking at it. */
  const outline = async () => {
    const text = await cdp.eval(
      `(() => {
        const root = document.querySelector('#root');
        return (root?.innerText || '').replace(/\\s+/g,' ').trim().slice(0, 220);
      })()`,
    );
    console.log(`    ${text}`);
    return text;
  };

  /* The screens are captured at 1200 by 720, the size the documentation
     uses. */
  await cdp.send("Emulation.setDeviceMetricsOverride", {
    width: 1200,
    height: 720,
    deviceScaleFactor: 1,
    mobile: false,
  });
  await sleep(1200);

  const wants = (group) => ONLY === "all" || ONLY === group;

  if (wants("screens")) {
    console.log("\n== the screens ==");
    /* The settings screens draw their own frame, so the app is opened again
       before the sidebar is used. */
    await backToApp();
    const screens = [
      ["dash", "dashboard"],
      ["new", "new-session"],
      ["tools", "tools-and-mcp"],
      ["board", "board"],
      ["skills", "skills"],
      ["auto", "automations"],
    ];
    for (const [target, name] of screens) {
      await view(target);
      await outline();
      await shot(name);
    }

    console.log("\n== the settings ==");
    for (const [page, name] of [
      ["hub", "settings-hub"],
      ["adv", "settings-engines"],
      ["providers", "settings-providers"],
      ["ollama", "settings-local-models"],
      ["perms", "settings-permissions"],
      ["voice", "settings-voice-avatar"],
    ]) {
      await settings(page);
      await outline();
      await shot(name);
    }
    await backToApp();

    console.log("\n== the avatar ==");
    await view("new");
    const stage = JSON.parse(
      await cdp.eval(`(() => {
        const el = document.querySelector('#av');
        if (!el) return JSON.stringify({ error: 'no stage' });
        const r = el.getBoundingClientRect();
        return JSON.stringify({
          x: Math.round(r.x), y: Math.round(r.y),
          w: Math.round(r.width), h: Math.round(r.height),
        });
      })()`),
    );
    if (stage.error) {
      console.log("  [WARN] there is no stage on screen");
    } else {
      await shot("avatar-panel", {
        x: stage.x,
        y: stage.y,
        width: stage.w,
        height: stage.h,
        scale: 1,
      });
    }
    /* The panel collapses to a tile and comes back. */
    await cdp.eval(`document.querySelector('[data-a="avt"]')?.click()`);
    await sleep(1400);
    await shot("avatar-collapsed");
    await cdp.eval(`document.querySelector('[data-a="avt"]')?.click()`);
    await sleep(1200);
  }

  /* The conversation: one real question, one real answer, so the chat screen
     shows a conversation and not an empty composer. It needs a provider that
     can answer. */
  if (wants("chat")) {
    console.log("\n== a real conversation ==");
    await view("new");
    const prompt =
      "In two short sentences, what is a local-first AI agent?";
    await cdp.eval(`(() => {
      const el = document.querySelector('#dr');
      if (!el) return false;
      el.focus();
      el.value = ${JSON.stringify(prompt)};
      el.dispatchEvent(new Event('input', {bubbles:true}));
      return true;
    })()`);
    await sleep(600);
    await cdp.eval(`document.querySelector('[data-a="send"]')?.click()`);
    console.log("  sent");

    let answered = false;
    for (let attempt = 0; attempt < 120; attempt++) {
      await sleep(1000);
      const text = await cdp.eval(
        `(() => {
          const wrap = document.querySelector('main.main .body .wrap');
          return (wrap?.innerText || '').replace(/\\s+/g,' ').trim();
        })()`,
      );
      if (
        text.length > prompt.length + 120 &&
        !/Thinking|Reading|Editing/i.test(text)
      ) {
        answered = true;
        break;
      }
    }
    if (!answered) {
      console.log("  [WARN] no answer arrived; the screen is not captured");
    } else {
      await sleep(2000);
      await shot("chat-session");
    }
  }

  /* The responsive pass: the window is resized for real and the client area
     is measured, so the capture is the layout at that size. The window frame
     takes 16 px across and 39 px down, so the outer size is the client size
     plus that frame. */
  if (wants("responsive")) {
    console.log("\n== the responsive pass ==");
    await cdp.send("Emulation.clearDeviceMetricsOverride");
    await sleep(800);

    for (const [width, height] of [
      [1280, 720],
      [1000, 700],
      [800, 600],
    ]) {
      moveWindow(width + 16, height + 39);
      let client = null;
      for (let attempt = 0; attempt < 8; attempt++) {
        await sleep(1000);
        client = JSON.parse(
          await cdp.eval(`JSON.stringify({
            w: window.innerWidth,
            h: window.innerHeight,
          })`),
        );
        if (client.w === width && client.h === height) break;
      }
      if (client.w !== width || client.h !== height) {
        console.log(
          `  [WARN] the client area is ${client.w}x${client.h}, not ${width}x${height}`,
        );
      }
      await view("new");
      await shot(`chat-${width}x${height}`);
    }
  }

  console.log(`\n${written.length} files written`);
  /* The socket is closed, so the script ends instead of waiting on it. */
  ws.close();
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
