#!/usr/bin/env node
// XELOXY UI smoke test.
//
// It drives the live desktop shell (Tauri WebView2) over the Chrome
// DevTools Protocol and checks the things that break silently: a JavaScript
// error stops the whole module, a wrong element id makes a render a no-op,
// and a control that was renamed still looks fine in the source.
//
// The interface is the rebuilt one: the whole app is drawn into #root, the
// screens are reached through [data-a] actions, and the profile gate comes
// first when the profile has a password.
//
// Usage:
//   node tools/ui-smoke/smoke.js [--port 9222] [--target http://127.0.0.1:PORT/]
//
// The desktop shell must be running with the remote debugging port open:
//
//   $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222"
//   $env:XELOXY_HOME = "E:\XELOXY-Rust\profile-wpc"
//   & "target\release\xeloxy-desktop.exe"
//
// The script exits 0 when every check passes and 1 when one fails, so it
// can be run before every UI commit.

const args = process.argv.slice(2);
const argValue = (name, fallback) => {
  const index = args.indexOf(name);
  return index >= 0 && args[index + 1] ? args[index + 1] : fallback;
};

const CDP_PORT = argValue("--port", process.env.XELOXY_CDP_PORT || "9222");
const CDP_LIST = `http://127.0.0.1:${CDP_PORT}/json`;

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
  console.log("XELOXY UI smoke test");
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

  /* Enabling the log domain replays the entries the page already holds,
     so a failure from an earlier session would be judged as if it had
     happened during this run. The entries are cleared first, so the
     console check is about this run and nothing else. */
  await cdp.send("Log.clear");
  /* Log.clear empties the browser's buffer, but the replayed entries have
     already arrived here. They are dropped as well, so an error left in
     the page by an earlier run is not counted against this one. */
  cdp.events.length = 0;

  /* Reload so the load-time output is captured too. The page is opened at
     the app's own address, without the development fixtures: the smoke
     test checks the real app, not the sample screens. */
  const appUrl = new URL(page.url);
  appUrl.search = "";
  await cdp.send("Page.navigate", { url: appUrl.toString() });
  await sleep(6000);

  /* The window keeps the size it was left at, so the layout checks would
     otherwise depend on whatever size the app happened to be opened in. */
  await cdp.send("Emulation.setDeviceMetricsOverride", {
    width: 1440,
    height: 900,
    deviceScaleFactor: 1,
    mobile: false,
  });
  await sleep(800);

  console.log("\n== the profile gate ==");
  /* The local profile gate is a lock screen: the app behind it is there,
     but a person cannot use it until they sign in. */
  const gateUp = await cdp.eval(`!!document.querySelector('#gate-form')`);
  if (gateUp) {
    const password = process.env.XELOXY_SMOKE_PASSWORD || "";
    check(
      "the gate is up and the password is available to the test",
      !!password,
      password ? "" : "XELOXY_SMOKE_PASSWORD is not set",
    );
    if (password) {
      await cdp.eval(`(() => {
        const field = document.querySelector('#gate-password');
        field.value = ${JSON.stringify(password)};
        field.dispatchEvent(new Event('input', {bubbles:true}));
        document.querySelector('#gate-form').requestSubmit();
        return true;
      })()`);
      await sleep(4000);
    }
  } else {
    check("the profile is not locked", true, "no gate");
  }

  const behindGate = await cdp.eval(
    `!!document.querySelector('#gate-form') && !!document.querySelector('.app')`,
  );
  check(
    "the app is not drawn while the profile is locked",
    !behindGate,
    behindGate ? "the app is on screen behind the gate" : "",
  );

  /* The lock belongs to the backend, so a page that is loaded again after
     the sign-in opens the app rather than asking for the password a second
     time. */
  await cdp.send("Page.reload", { ignoreCache: true });
  await sleep(7000);
  const gateAgain = await cdp.eval(`!!document.querySelector('#gate-form')`);
  check(
    "the password is not asked for again when the page is loaded again",
    !gateAgain,
    gateAgain ? "the gate came back" : "",
  );

  console.log("\n== console ==");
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

  check(
    "no console errors, exceptions or log errors",
    consoleErrors.length === 0 && exceptions.length === 0 && logErrors.length === 0,
    [...consoleErrors, ...exceptions, ...logErrors].join(" | "),
  );

  console.log("\n== the shell ==");
  const shell = JSON.parse(
    await cdp.eval(`(() => {
      const box = (el) => el ? { w: Math.round(el.getBoundingClientRect().width), h: Math.round(el.getBoundingClientRect().height) } : null;
      const canvas = document.querySelector('#av');
      return JSON.stringify({
        app: !!document.querySelector('.app'),
        sidebar: box(document.querySelector('.sd')),
        main: box(document.querySelector('.main')),
        avatar: box(document.querySelector('.av')),
        canvas: box(canvas),
        fallback: (() => { const f = document.querySelector('#avatar-fallback'); return f ? !f.hidden : false; })(),
        nav: [...document.querySelectorAll('.sd .it')].map(e => e.textContent.trim()).filter(Boolean),
        profile: document.querySelector('.sd .lb b')?.textContent.trim() || '',
      });
    })()`),
  );
  check(
    "the shell has a sidebar, a main area and the avatar panel",
    shell.app && shell.sidebar?.w >= 200 && shell.main?.w > 300 && shell.avatar?.w > 100,
    JSON.stringify(shell),
  );
  check(
    "the avatar has a canvas with a size",
    shell.canvas?.w > 100 && shell.canvas?.h > 100,
    JSON.stringify(shell.canvas),
  );
  check(
    "the avatar did not fall back",
    !shell.fallback,
    shell.fallback ? "the fallback notice is on screen" : "",
  );
  check(
    "the navigation carries the screens of the reference",
    ["New session", "Dashboard", "Automations", "Board", "Skills", "Tools & MCP"].every(
      (label) => shell.nav.some((item) => item.startsWith(label)),
    ),
    shell.nav.join(" | "),
  );
  check(
    "the profile footer names the local profile",
    shell.profile.length > 0,
    `profile=${shell.profile}`,
  );

  console.log("\n== every screen renders ==");
  for (const view of ["new", "dash", "auto", "board", "skills", "tools"]) {
    await cdp.eval(
      `document.querySelector('[data-a="nav"][data-v="${view}"]')?.click()`,
    );
    await sleep(1200);
    const result = JSON.parse(
      await cdp.eval(`(() => {
        const main = document.querySelector('.main');
        const text = main ? main.innerText.trim() : '';
        return JSON.stringify({
          chars: text.length,
          head: text.replace(/\\s+/g, ' ').slice(0, 70),
          active: document.querySelector('.sd .it.on')?.textContent.trim() || '',
        });
      })()`),
    );
    check(
      `the ${view} screen shows real content`,
      result.chars > 40,
      `${result.chars} chars — ${result.head}`,
    );
  }

  console.log("\n== the automations ==");
  /* The automations screen writes to the backend, so it is checked by
     creating one through the form and seeing it come back in the list. */
  await cdp.eval(`document.querySelector('[data-a="nav"][data-v="auto"]')?.click()`);
  await sleep(1200);
  const autoName = `Smoke automation ${Date.now().toString(36)}`;
  const autoOpen = JSON.parse(
    await cdp.eval(`(() => {
      const button = document.querySelector('[data-a="aadd"]');
      if (!button || button.disabled) return JSON.stringify({ ok: false });
      button.click();
      return JSON.stringify({ ok: !!document.querySelector('#an') && !!document.querySelector('#ap') });
    })()`),
  );
  check(
    "the new automation button opens a real form",
    autoOpen.ok,
    autoOpen.ok ? "" : "the button is missing or disabled",
  );
  await cdp.eval(`(() => {
    const name = document.querySelector('#an');
    const prompt = document.querySelector('#ap');
    if (!name || !prompt) return;
    name.value = ${JSON.stringify(autoName)};
    prompt.value = 'Say hello';
    document.querySelector('[data-a="asave"]')?.click();
  })()`);
  await sleep(1500);
  const autoList = JSON.parse(
    await cdp.eval(`(() => {
      const names = [...document.querySelectorAll('.cd.pad.row b')].map(e => e.textContent.trim());
      return JSON.stringify({ found: names.some(n => n.includes(${JSON.stringify(autoName)})) });
    })()`),
  );
  check(
    "a created automation appears in the list",
    autoList.found,
    autoList.found ? "" : "the new automation was not shown",
  );
  /* Leave the profile as it was found. */
  await cdp.eval(`(async () => {
    const answer = await fetch('/api/automations').then(r => r.json()).catch(() => ({ automations: [] }));
    const item = (answer.automations || []).find(a => a.n === ${JSON.stringify(autoName)});
    if (item) await fetch('/api/automations/remove', {
      method: 'POST', headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id: item.id }),
    }).catch(() => {});
  })()`);
  await sleep(600);

  console.log("\n== the board ==");
  /* The board is the part of the interface that writes to the backend, so
     it is checked by making a card and opening it. */
  await cdp.eval(`document.querySelector('[data-a="nav"][data-v="board"]')?.click()`);
  await sleep(1200);
  const boardTitle = `Smoke card ${Date.now().toString(36)}`;
  const board = JSON.parse(
    await cdp.eval(`(() => {
      const column = document.querySelector('.bl');
      const list = column?.dataset.list || '';
      const field = document.querySelector('#nc' + list);
      if (!field) return JSON.stringify({ error: 'no card field' });
      field.value = ${JSON.stringify(boardTitle)};
      field.dispatchEvent(new Event('input', {bubbles:true}));
      column.querySelector('[data-a="cadd"]').click();
      return JSON.stringify({ list });
    })()`),
  );
  await sleep(1500);
  const boardAfter = JSON.parse(
    await cdp.eval(`(() => {
      const cards = [...document.querySelectorAll('.bc')].map(e => e.textContent.trim());
      const card = [...document.querySelectorAll('.bc')].find(e => e.textContent.includes(${JSON.stringify(boardTitle)}));
      if (card) card.click();
      return JSON.stringify({
        cards: cards.length,
        found: cards.some(text => text.includes(${JSON.stringify(boardTitle)})),
      });
    })()`),
  );
  await sleep(1000);
  const cardModal = JSON.parse(
    await cdp.eval(`(() => {
      const modal = document.querySelector('.md');
      return JSON.stringify({
        open: !!modal,
        title: modal?.querySelector('[data-f="t"]')?.value || '',
        labels: modal ? modal.querySelectorAll('[data-a="clb"]').length : 0,
      });
    })()`),
  );
  check(
    "a card is added to the board and opens",
    boardAfter.found && cardModal.open && cardModal.title === boardTitle,
    JSON.stringify({ ...board, ...boardAfter, ...cardModal }),
  );
  /* The card is taken off the board again, so the test leaves nothing
     behind. */
  await cdp.eval(`(() => {
    const modal = document.querySelector('.md');
    const remove = modal?.querySelector('[data-a="cdel"]');
    if (!remove) return false;
    window.confirm = () => true;
    remove.click();
    return true;
  })()`);
  await sleep(1200);

  console.log("\n== the composer ==");
  await cdp.eval(`document.querySelector('[data-a="nav"][data-v="new"]')?.click()`);
  await sleep(1000);
  const composer = JSON.parse(
    await cdp.eval(`(() => {
      const field = document.querySelector('#dr');
      const chip = document.querySelector('.cmp .chip');
      return JSON.stringify({
        field: !!field,
        placeholder: field?.placeholder || '',
        chip: chip?.textContent.trim() || '',
        workspaceChip: !!document.querySelector('.cmp [data-a="wchip"]'),
        send: !!document.querySelector('.cmp [data-a="send"]'),
      });
    })()`),
  );
  check(
    "the composer carries a field, a model chip, a workspace chip and a send button",
    composer.field && composer.chip.length > 0 && composer.workspaceChip && composer.send,
    JSON.stringify(composer),
  );

  console.log("\n== the voice ==");
  /* The speech is made by the backend and played by the page. A decoder
     that reads the samples without writing them leaves the buffer silent,
     and the button then does nothing without saying so. The buffer the page
     builds is watched, so a silent one is caught here. */
  const voices = await (await fetch(`${appUrl.origin}/api/voices`)).json();
  const canSpeak = (voices.voices || []).some(
    (voice) => voice.available && !String(voice.engine).includes("stt"),
  );
  if (!canSpeak) {
    check(
      "the speech the page plays is not silent",
      true,
      "no text to speech voice is available on this machine",
    );
  } else {
    await cdp.eval(`(() => {
      window.__voicePeaks = [];
      const Source = window.AudioBufferSourceNode;
      if (!Source) return false;
      const original = Source.prototype.start;
      if (Source.prototype.__voicePatched) return true;
      Source.prototype.start = function (...args) {
        /* The buffer is filled after it is made, so the peak is read when
           the source starts, which is after the samples are in it. */
        const buffer = this.buffer;
        let peak = 0;
        if (buffer) {
          for (let channel = 0; channel < buffer.numberOfChannels; channel += 1) {
            const data = buffer.getChannelData(channel);
            for (let index = 0; index < data.length; index += 1) {
              const value = Math.abs(data[index]);
              if (value > peak) peak = value;
            }
          }
        }
        window.__voicePeaks.push({
          peak,
          length: buffer ? buffer.length : 0,
          rate: buffer ? buffer.sampleRate : 0,
        });
        return original.apply(this, args);
      };
      Source.prototype.__voicePatched = true;
      return true;
    })()`);
    await cdp.eval(`document.querySelector('[data-a="speak"]')?.click()`);
    await sleep(7000);
    const voice = JSON.parse(
      await cdp.eval(`JSON.stringify(window.__voicePeaks || [])`),
    );
    check(
      "the speech the page plays is not silent",
      voice.length > 0 && voice.some((entry) => entry.peak > 0.01),
      JSON.stringify(voice),
    );
  }

  console.log("\n== the model menu ==");
  await cdp.eval(`document.querySelector('.cmp [data-a="mdl"]')?.click()`);
  await sleep(800);
  const modelMenu = JSON.parse(
    await cdp.eval(`(() => {
      const pop = document.querySelector('.pop');
      return JSON.stringify({
        open: !!pop,
        search: !!document.querySelector('.pop [data-a="mq"]'),
        models: document.querySelectorAll('.pop [data-a="pm"]').length,
        effort: !!document.querySelector('.pop [data-a="pe"]'),
        engine: !!document.querySelector('.pop [data-a="pg"]'),
      });
    })()`),
  );
  /* The effort control is there when the model in use has effort levels,
     and it is left out when it does not. The model in use is the one the
     chip names, and the list of models comes from the backend, so the test
     reads both rather than guessing. */
  const modelList = await (
    await fetch(`${appUrl.origin}/api/models`)
  ).json();
  const inUse = (modelList.models || []).find(
    (model) => model.display_name && composer.chip.startsWith(model.display_name),
  );
  const expectsEffort = !!inUse && (inUse.effort_levels || []).length > 0;
  check(
    "the model menu carries the search, the models, the effort and the engine",
    modelMenu.open &&
      modelMenu.search &&
      modelMenu.models >= 1 &&
      modelMenu.effort === expectsEffort &&
      modelMenu.engine,
    JSON.stringify({ ...modelMenu, expectsEffort, inUse: inUse?.id || null }),
  );

  await cdp.eval(`(() => {
    const field = document.querySelector('.pop [data-a="mq"]');
    field.value = 'zzzz-no-such-model';
    field.dispatchEvent(new Event('input', {bubbles:true}));
    return true;
  })()`);
  await sleep(600);
  const filtered = await cdp.eval(
    `document.querySelectorAll('.pop [data-a="pm"]').length`,
  );
  check("the model menu filters as you type", filtered === 0, `${filtered} rows left`);
  await cdp.eval(`document.dispatchEvent(new KeyboardEvent('keydown', {key:'Escape'}))`);
  await sleep(400);

  console.log("\n== the workspace menu ==");
  await cdp.eval(`document.querySelector('.cmp [data-a="wchip"]')?.click()`);
  await sleep(700);
  const workspaceMenu = JSON.parse(
    await cdp.eval(`(() => {
      const pop = document.querySelector('.pop');
      return JSON.stringify({
        open: !!pop,
        choices: document.querySelectorAll('.pop [data-a="wsel"]').length,
        add: !!document.querySelector('.pop [data-a="wsAdd"]'),
      });
    })()`),
  );
  check(
    "the workspace menu lists the workspaces and offers to add one",
    workspaceMenu.open && workspaceMenu.choices >= 1 && workspaceMenu.add,
    JSON.stringify(workspaceMenu),
  );
  await cdp.eval(`document.dispatchEvent(new KeyboardEvent('keydown', {key:'Escape'}))`);
  await sleep(400);

  console.log("\n== a conversation ==");
  /* A conversation is made for this check, so the check does not depend on
     what the person left in the sidebar. */
  const TITLE = `Smoke test ${Date.now().toString(36)}`;
  await cdp.eval(
    `fetch('/api/sessions', {
      method: 'POST',
      headers: {'Content-Type':'application/json'},
      body: JSON.stringify({title: ${JSON.stringify(TITLE)}}),
    }).then(r => r.ok)`,
  );
  await sleep(1500);
  let opened = false;
  for (let attempt = 0; attempt < 40 && !opened; attempt++) {
    opened = JSON.parse(
      await cdp.eval(`(() => {
        /* The conversations of a closed workspace are not on screen, so the
           workspaces are opened first. */
        document.querySelectorAll('.sd [data-a="ws"]').forEach((button) => {
          if (button.getAttribute('aria-expanded') === 'false') button.click();
        });
        const row = [...document.querySelectorAll('[data-a="chat"]')]
          .find(el => el.textContent.trim() === ${JSON.stringify(TITLE)});
        if (row) { row.click(); return true; }
        return false;
      })()`),
    );
    if (!opened) await sleep(750);
  }
  check("a conversation opens from the sidebar", opened, TITLE);

  await sleep(1200);
  const chat = JSON.parse(
    await cdp.eval(`(() => {
      const main = document.querySelector('.main');
      return JSON.stringify({
        chars: (main?.innerText || '').trim().length,
        composer: !!document.querySelector('#dr'),
        avatar: !!document.querySelector('.av'),
      });
    })()`),
  );
  check(
    "the conversation screen carries the transcript and the composer",
    chat.chars > 20 && chat.composer,
    JSON.stringify(chat),
  );

  await cdp.eval(`(() => {
    const field = document.querySelector('#dr');
    field.value = 'Reply with exactly: SMOKE OK';
    field.dispatchEvent(new Event('input', {bubbles:true}));
    document.querySelector('.cmp [data-a="send"]').click();
    return true;
  })()`);
  await sleep(2500);
  const sent = JSON.parse(
    await cdp.eval(`(() => {
      const text = document.querySelector('.main')?.innerText || '';
      return JSON.stringify({
        hasMessage: text.includes('SMOKE OK'),
        busy: !!document.querySelector('.cmp [data-a="stop"]'),
      });
    })()`),
  );
  check(
    "the message is sent and the transcript holds it",
    sent.hasMessage,
    sent.hasMessage ? "" : "the transcript does not carry the message",
  );

  /* The words have gone to the agent, so the field is empty. A draw reads
     the field back into the store, so clearing only the store would put
     the words back on screen. */
  const fieldAfterSend = await cdp.eval(
    `(() => { const field = document.querySelector('#dr'); return field ? field.value : null; })()`,
  );
  check(
    "the composer is empty once the message has been sent",
    fieldAfterSend === "",
    `the field still holds ${JSON.stringify(fieldAfterSend)}`,
  );

  /* The engine may be slow, and a failed request is an answer too. The
     backend waits up to five minutes for the engine before it gives up, so
     the check waits a little longer than that. */
  let finished = false;
  const runStarted = Date.now();
  for (let attempt = 0; attempt < 170 && !finished; attempt++) {
    await sleep(2000);
    finished = await cdp.eval(
      `!document.querySelector('.cmp [data-a="stop"]')`,
    );
  }
  const answered = JSON.parse(
    await cdp.eval(`(() => {
      const text = document.querySelector('.main')?.innerText || '';
      return JSON.stringify({
        reply: text.includes('SMOKE OK') && text.split('SMOKE OK').length > 2,
        failed: /could not|failed|error/i.test(text),
      });
    })()`),
  );
  check(
    "the run finishes and the transcript carries the answer or the failure",
    finished && (answered.reply || answered.failed),
    JSON.stringify({ ...answered, finished, seconds: Math.round((Date.now() - runStarted) / 1000) }),
  );

  console.log("\n== the settings ==");
  await cdp.eval(`document.querySelector('[data-a="acct"]')?.click()`);
  await sleep(700);
  await cdp.eval(`document.querySelector('[data-a="sub2"]')?.click()`);
  await sleep(1200);
  const settings = JSON.parse(
    await cdp.eval(`(() => {
      const body = document.querySelector('.sc');
      return JSON.stringify({
        open: !!body,
        chars: (body?.innerText || '').trim().length,
        groups: [...document.querySelectorAll('.sc .set-section > b')].map(g => g.textContent.trim()),
        cards: document.querySelectorAll('.sc .set-hub-card').length,
      });
    })()`),
  );
  check(
    "the settings open as a hub of cards",
    settings.open && settings.chars > 40 && settings.cards >= 4,
    JSON.stringify(settings),
  );

  for (const sub of ["prefs", "perms", "adv", "providers", "ollama", "voice", "appearance", "keys", "updates", "account"]) {
    await cdp.eval(`document.querySelector('[data-a="sub"][data-v="${sub}"]')?.click()`);
    await sleep(700);
    const screen = JSON.parse(
      await cdp.eval(`(() => {
        const body = document.querySelector('.sc');
        const text = (body?.innerText || '').trim();
        return JSON.stringify({ chars: text.length, head: text.replace(/\\s+/g, ' ').slice(0, 60) });
      })()`),
    );
    check(
      `the ${sub} settings screen shows real content`,
      screen.chars > 30,
      `${screen.chars} chars — ${screen.head}`,
    );
  }

  /* The Integrations page reports the state the backend found, not a state
     the interface cycles on its own. */
  await cdp.eval(`document.querySelector('[data-a="sub"][data-v="integrations"]')?.click()`);
  await sleep(700);
  const kiri = JSON.parse(
    await cdp.eval(`(async () => {
      const answer = await fetch('/api/integrations/kiri').then(r => r.json()).catch(() => ({}));
      const text = document.querySelector('.sc')?.innerText || '';
      return JSON.stringify({
        state: answer.state || '',
        shown: text.includes('Not found') || text.includes('Installed') || text.includes('Running'),
      });
    })()`),
  );
  check(
    "the integrations page shows the state the backend found",
    ["missing", "stopped", "running"].includes(kiri.state) && kiri.shown,
    `state=${kiri.state}, shown=${kiri.shown}`,
  );

  console.log("\n== the MCP sheet ==");
  /* The settings replace the whole shell, so the app is opened again from
     the settings' own "Back to app" button. */
  await cdp.eval(`document.querySelector('[data-a="nav"][data-v="new"]')?.click()`);
  await sleep(900);
  await cdp.eval(`document.querySelector('[data-a="nav"][data-v="tools"]')?.click()`);
  await sleep(1200);
  await cdp.eval(`document.querySelector('[data-a="mcpa"]')?.click()`);
  await sleep(900);
  const sheet = JSON.parse(
    await cdp.eval(`(() => {
      const modal = document.querySelector('.ov .md');
      return JSON.stringify({
        open: !!modal,
        title: modal?.querySelector('b')?.textContent || '',
        types: [...document.querySelectorAll('.ov [data-a="mt"]')].map(b => b.dataset.v),
        name: !!document.querySelector('.ov #mn'),
        url: !!document.querySelector('.ov #mu'),
        close: !!document.querySelector('.ov [data-a="mx"]'),
      });
    })()`),
  );
  check(
    "the MCP sheet opens with the two kinds of server",
    sheet.open && sheet.types.join(",") === "remote,local" && sheet.name && sheet.close,
    JSON.stringify(sheet),
  );
  await cdp.eval(`document.querySelector('.ov [data-a="mx"]')?.click()`);
  await sleep(600);
  const closed = await cdp.eval(`!document.querySelector('.ov')`);
  check("the MCP sheet closes", closed);

  console.log("\n== the toast ==");
  await cdp.eval(`document.querySelector('[data-a="T"]')?.click()`);
  await sleep(600);
  const toast = await cdp.eval(`(() => {
    const node = document.querySelector('.tst');
    return node ? node.textContent.trim() : '';
  })()`);
  check("an action shows a message", toast.length > 0, toast);

  console.log("\n== the keyboard ==");
  await cdp.eval(
    `document.dispatchEvent(new KeyboardEvent('keydown', {key:'n', ctrlKey:true, bubbles:true}))`,
  );
  await sleep(900);
  const afterCtrlN = await cdp.eval(
    `document.querySelector('.sd .it.on')?.textContent.trim() || ''`,
  );
  check(
    "Ctrl+N goes to the new-session screen",
    afterCtrlN.startsWith("New session"),
    afterCtrlN,
  );

  await cdp.eval(
    `document.dispatchEvent(new KeyboardEvent('keydown', {key:'Escape', bubbles:true}))`,
  );
  await sleep(400);

  const failed = checks.filter((c) => !c.ok);
  console.log(`\n${checks.length - failed.length}/${checks.length} checks passed`);
  if (failed.length) {
    console.log("failed:");
    failed.forEach((c) => console.log(`  - ${c.name}${c.detail ? ` (${c.detail})` : ""}`));
  }
  ws.close();
  process.exit(failed.length ? 1 : 0);
})().catch((err) => {
  console.error(`smoke test failed: ${err.message}`);
  process.exit(1);
});
