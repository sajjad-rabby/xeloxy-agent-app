#!/usr/bin/env node
// XELOXY parity capture.
//
// It drives the running desktop shell (Tauri WebView2) over the Chrome
// DevTools Protocol and captures the screens the parity report talks about,
// from the release build, with real data.
//
// Usage:
//   node tools/ui-capture/capture.js [--port 9222] [--out docs/screenshots]
//
// The desktop shell must be running with the remote debugging port open:
//
//   $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222"
//   $env:XELOXY_HOME = "E:\XELOXY-Rust\profile-wpc"
//   & "target\release\xeloxy-desktop.exe"
//
// The script writes one PNG per screen and prints what it wrote. It never
// changes the profile's data: it only looks at the interface.

const fs = require("fs");
const path = require("path");
const { execFileSync } = require("child_process");

const args = process.argv.slice(2);
const argValue = (name, fallback) => {
  const index = args.indexOf(name);
  return index >= 0 && args[index + 1] ? args[index + 1] : fallback;
};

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
  const shot = async (name) => {
    const result = await cdp.send("Page.captureScreenshot", { format: "png" });
    const file = path.join(OUT, `${name}.png`);
    fs.writeFileSync(file, Buffer.from(result.data, "base64"));
    written.push(file);
    console.log(`  wrote ${file}`);
  };

  /* The local profile gate is a lock screen. The capture signs in the same
     way a person does, so the screens are the ones behind the gate. */
  const gateUp = await cdp.eval(`!!document.querySelector('#gate-form')`);
  if (gateUp) {
    const password = process.env.XELOXY_SMOKE_PASSWORD || "";
    if (!password) throw new Error("the profile gate is up and no password was given");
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

  /* Wait for the app to finish booting. */
  await cdp.eval(`(async () => {
    for (let i = 0; i < 80; i++) {
      const dashboard = document.querySelector('#view-dashboard');
      if (dashboard && !dashboard.hidden) break;
      await new Promise(r => setTimeout(r, 250));
    }
    return true;
  })()`);
  await sleep(1500);

  const view = async (name) => {
    /* The shell reaches its screens through the sidebar's nav actions. */
    const screens = { dashboard: "dash", chat: "new", mcp: "tools" };
    const target = screens[name] || name;
    await cdp.eval(
      `document.querySelector('[data-a="nav"][data-v="${target}"]')?.click()`,
    );
    await sleep(2200);
  };

  const settings = async (tab) => {
    await cdp.eval(`document.querySelector('#profile-button').click()`);
    await sleep(1600);
    /* The hub is the screen the settings open on; it has no tab of its own. */
    if (tab && tab !== "hub") {
      await cdp.eval(`document.querySelector('[data-settings-tab="${tab}"]').click()`);
      await sleep(1800);
    }
  };

  const backToApp = async () => {
    await cdp.eval(`document.querySelector('#settings-back')?.click()`);
    await sleep(1200);
  };

  /* The parity screens are captured at the mockup's own size, so the two
     halves of the comparison are the same size. */
  await cdp.send("Emulation.setDeviceMetricsOverride", {
    width: 1200,
    height: 720,
    deviceScaleFactor: 1,
    mobile: false,
  });
  await sleep(1200);

  console.log("\n== the parity screens ==");
  if (ONLY === "all" || ONLY === "parity") {
    await view("dashboard");
    await shot("wp-b-home");

    await view("chat");
    await shot("wp-b-new-chat");
    await shot("wp-b-shell-session");

    await view("mcp");
    await shot("wp-b-tools-and-mcp");

    await settings("providers");
    await shot("wp-b-providers-and-models");
    await cdp.eval(`document.querySelector('#providers-connect')?.click()`);
    await sleep(1800);
    await shot("wp-b-connect-a-provider");
    await cdp.eval(`document.querySelector('#modal-close')?.click()`);
    await sleep(800);

    await settings("local-models");
    await shot("wp-b-local-models");

    await settings("permissions");
    await shot("wp-b-permissions");

    await settings("hub");
    await shot("wp-b-shell-settings");

    await settings("engines");
    await shot("wp-b-shell-settings-engines");

    await settings("voice");
    await shot("wp-b-shell-settings-voice");

    /* The collapsed avatar is a small round tile inside its panel. */
    await backToApp();
    await view("chat");
    await cdp.eval(`(() => {
      const app = document.querySelector('#app');
      if (app && app.classList.contains('avatar-collapsed')) {
        document.querySelector('#avatar-panel-toggle').click();
      }
      return true;
    })()`);
    await sleep(1500);
    await shot("wp-b-avatar-collapsed");
    await cdp.eval(`(() => {
      const app = document.querySelector('#app');
      if (app && !app.classList.contains('avatar-collapsed')) {
        document.querySelector('#avatar-panel-toggle').click();
      }
      return true;
    })()`);
    await sleep(1200);
  }

  /* The responsive pass: the window is resized for real and the client area
     is measured, so the capture is the layout at that size. The window frame
     takes 16 px across and 39 px down, so the outer size is the client size
     plus that frame. */
  console.log("\n== the responsive pass ==");
  await cdp.send("Emulation.clearDeviceMetricsOverride");
  await sleep(800);

  if (ONLY === "all" || ONLY === "responsive") {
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
    await view("chat");
    await shot(`wp-b-${width}x${height}`);
    }
  }

  /* The extras: the live engine details, the mouth frames and the failed
     MCP row. These are the pieces of evidence the checkpoint report names. */
  if (ONLY === "all" || ONLY === "extras") {
    console.log("\n== the live engine details ==");
    await cdp.send("Emulation.setDeviceMetricsOverride", {
      width: 1200,
      height: 720,
      deviceScaleFactor: 1,
      mobile: false,
    });
    await sleep(1000);
    await cdp.eval(`document.querySelector('#engine-pill')?.click()`);
    await sleep(1200);
    const engineText = await cdp.eval(
      `document.querySelector('#status-details-body')?.innerText.trim() || ''`,
    );
    console.log(`  the engine says: ${engineText.replace(/\s+/g, " ").slice(0, 220)}`);
    await shot("wp-b-engine-details");
    await cdp.eval(`document.querySelector('#engine-pill')?.click()`);
    await sleep(600);

    console.log("\n== the mouth frames ==");
    await cdp.eval(`document.querySelector('#profile-button').click()`);
    await sleep(1600);
    await cdp.eval(`document.querySelector('[data-settings-tab="voice"]').click()`);
    await sleep(1800);
    const stage = JSON.parse(
      await cdp.eval(`(() => {
        const el = document.querySelector('#stage-body');
        if (!el) return JSON.stringify({ error: 'no stage' });
        const r = el.getBoundingClientRect();
        return JSON.stringify({
          x: Math.round(r.x), y: Math.round(r.y),
          w: Math.round(r.width), h: Math.round(r.height),
          mouth: el.dataset.mouth || null,
        });
      })()`),
    );
    if (stage.error) {
      console.log("  [WARN] there is no stage on screen");
    } else {
      const clip = {
        x: stage.x,
        y: stage.y,
        width: stage.w,
        height: stage.h,
        scale: 1,
      };
      const frames = [];
      await cdp.eval(`document.querySelector('#voice-speak')?.click()`);
      for (let attempt = 0; attempt < 60 && frames.length < 2; attempt++) {
        await sleep(250);
        const mouth = await cdp.eval(
          `document.querySelector('#stage-body')?.dataset.mouth || null`,
        );
        if (mouth && !frames.includes(mouth)) {
          frames.push(mouth);
          const result = await cdp.send("Page.captureScreenshot", {
            format: "png",
            clip,
          });
          const file = path.join(OUT, `wp-b-lipsync-frame-${frames.length}.png`);
          fs.writeFileSync(file, Buffer.from(result.data, "base64"));
          written.push(file);
          console.log(`  wrote ${file} (mouth=${mouth})`);
        }
      }
      if (frames.length < 2) {
        console.log(
          `  [WARN] the mouth only showed ${frames.length} distinct frame(s): ${frames.join(", ")}`,
        );
      }
    }
    await backToApp();

    console.log("\n== the failed MCP row ==");
    await view("mcp");
    await sleep(1200);
    const failed = JSON.parse(
      await cdp.eval(`(() => {
        const rows = [...document.querySelectorAll('.mcp-table tbody tr[data-mcp-row]')];
        const row = rows.find(r => /Could not reach|Failed/i.test(r.innerText));
        if (!row) return JSON.stringify({ found: false, rows: rows.length });
        const button = [...row.querySelectorAll('button')].find(b => /details|more/i.test(b.innerText));
        if (button) button.click();
        return JSON.stringify({ found: true, rows: rows.length, text: row.innerText.replace(/\\s+/g,' ').slice(0,120) });
      })()`),
    );
    console.log(`  ${JSON.stringify(failed)}`);
    if (failed.found) {
      await sleep(1200);
      await shot("wp-b-tools-and-mcp-details-failed");
    }
  }

  /* The conversation controls: the row menu, the rename dialog, the delete
     confirmation and the session search. The dialogs are opened and closed
     again, so the profile's conversations are not changed. */
  if (ONLY === "all" || ONLY === "sessions") {
    console.log("\n== the conversation controls ==");
    await cdp.send("Emulation.setDeviceMetricsOverride", {
      width: 1200,
      height: 720,
      deviceScaleFactor: 1,
      mobile: false,
    });
    await sleep(1000);
    await view("chat");

    const opened = await cdp.eval(`(() => {
      const row = document.querySelector('#rail-sessions .sidebar-row');
      if (!row) return false;
      row.querySelector('.session-more').click();
      return true;
    })()`);
    if (!opened) {
      console.log("  [WARN] there is no conversation in the rail");
    } else {
      await sleep(700);
      await shot("wp-b-session-menu");

      await cdp.eval(`(() => {
        const item = [...document.querySelectorAll('.session-menu-item')]
          .find((b) => b.textContent === 'Rename');
        if (item) item.click();
        return true;
      })()`);
      await sleep(900);
      await shot("wp-b-session-rename");
      await cdp.eval(`document.querySelector('#modal-close')?.click()`);
      await sleep(700);

      await cdp.eval(`(() => {
        const row = document.querySelector('#rail-sessions .sidebar-row');
        if (!row) return false;
        row.querySelector('.session-more').click();
        const item = [...document.querySelectorAll('.session-menu-item')]
          .find((b) => b.textContent === 'Delete');
        if (item) item.click();
        return true;
      })()`);
      await sleep(900);
      await shot("wp-b-session-delete-confirm");
      await cdp.eval(`document.querySelector('#delete-cancel')?.click()`);
      await sleep(700);
    }

    await cdp.eval(`(() => {
      document.dispatchEvent(new KeyboardEvent('keydown', {
        key: 'F', ctrlKey: true, shiftKey: true, bubbles: true,
      }));
      return true;
    })()`);
    await sleep(900);
    await shot("wp-b-session-search");
    await cdp.eval(`document.querySelector('#modal-close')?.click()`);
    await sleep(500);
  }

  console.log(`\n${written.length} files written`);
  /* The socket is closed, so the script ends instead of waiting on it. */
  ws.close();
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
