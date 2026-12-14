# Contributing to the XELOXY interface

This is the onboarding for people who are going to work on the **UI**. It
covers where the code is, the rules it follows, how to add things, and what a
UI pull request has to prove before it merges.

If you are working on the Rust side instead, [`../CONTRIBUTING.md`](../CONTRIBUTING.md)
is the document you want.

---

## 1. Where the interface lives

Everything the person sees is in one folder:

```text
crates/xeloxy-ui/src/assets/
├── index.html            the page shell: the mount point and the panel roots
├── styles.css            the single source of truth for the visual language
├── app.js                the entry point: boot, the event wiring, the health check
├── modules/
│   ├── state.js          the one store
│   ├── render.js         the draw
│   ├── actions.js        what a control does
│   ├── api.js            every fetch to the local API, in one place
│   ├── dom.js            the small helpers every module shares
│   ├── drafts.js         the per-conversation draft store
│   ├── loader.js         the loading and empty states
│   ├── avatar.js         the nano-cube stage and its WebGL lifecycle
│   ├── computer.js       the desktop-takeover controls
│   ├── disassembler.js   the PE inspection table
│   ├── followups.js      the durable follow-up queue
│   ├── subagents.js      the sub-agent tracker
│   ├── model-list.js     the model catalogue and the effort levels
│   ├── model-marks.js    the deterministic provider marks
│   ├── provider-marks.js the provider marks that are drawn, not fetched
│   ├── gate.js           the sign-in and first-run setup screens
│   ├── views/            one module per screen
│   │   ├── shell.js      the sidebar, the header, the frame
│   │   ├── new-session.js
│   │   ├── chat.js
│   │   ├── dashboard.js
│   │   ├── automations.js
│   │   ├── board.js
│   │   ├── skills.js
│   │   ├── tools.js
│   │   ├── settings.js
│   │   └── modals.js     every modal in the app
│   └── components/       the pieces that more than one screen uses
│       ├── composer.js
│       ├── avatar-panel.js
│       ├── menus.js
│       └── icons.js
└── bundled-skills/       the skills that ship with the app
```

There is no build step and no framework. These are ES modules served straight
to the WebView2. Open a file, read it, change it, reload.

---

## 2. The four rules

These four rules are the whole interface architecture. A change that breaks
one of them is not a style change; it is a defect.

### 2.1 The store is the only state

`modules/state.js` holds one exported object. Every view **reads** from it.
Every action **writes** to it. There is no second copy of the state anywhere
in the frontend, and no module keeps its own private copy of anything the
person can see.

If a screen needs a new piece of state, add it to `state` and to the
`subscribe`/notify path. Do not introduce a module-level variable that a view
reads.

### 2.2 The whole interface is drawn from the store into `#root`

`modules/render.js` owns the drawing. A view is a function that returns a
string of markup; the shell wraps it; the result goes into `#root`. There is
no second draw path, no per-screen innerHTML assignment, and no partially
updated DOM.

When you add a screen, it gets a module in `modules/views/` **and** a route in
`modules/render.js` — not a second way to put a screen on the display.

### 2.3 A control carries a `data-a` action, and `actions.js` owns what it does

Every interactive element names its action:

```html
<button data-a="model.pick" data-model="some-model-id">...</button>
```

`modules/actions.js` maps that name to the function that runs. The view
decides **what** a control is; the action decides **what it does**. A view
that inlines behaviour is a view that cannot be tested and cannot be
audited.

### 2.4 An action that awaits must draw the screen itself

This is the one that catches everybody.

The click is drawn before the wait. So if an action changes the view *after*
an `await` and does not call `render()`, the screen never updates and the
button looks dead.

```js
/* Wrong: the screen changes, but nobody sees it. */
async function openSettings() {
  const settings = await call("/api/settings");
  state.settings = settings;
}

/* Right: the action draws the screen it changed. */
async function openSettings() {
  const settings = await call("/api/settings");
  state.settings = settings;
  render();
}
```

The account menu's **Settings** entry was exactly this bug. The smoke check
*"the settings open as a hub of cards"* now keeps it fixed. When you add a
check, add it there.

---

## 3. Honesty rules

These come from [`UI_SPEC.md`](UI_SPEC.md) and they are the difference between
an interface a person trusts and one they stop opening.

| Rule | What it means in practice |
| --- | --- |
| **Never invent state** | Engine state, provider state and MCP state are read from the backend and shown as they are. If the backend has not answered yet, show a loading state, not a plausible value. |
| **No dummy data** | A screen whose backend does not exist yet shows an honest empty state, or a disabled control with a reason. Never a fake row, a fake chat, a fake provider. |
| **A status is shown only when it was proven** | Do not show "connected" until the backend said connected. |
| **An error is one plain sentence with an action** | Not a ticked step, not an internal identifier, not a stack trace. "The engine did not answer. Retry." |
| **No silent fallback** | Any engine, model or sandbox fallback is visible in the interface and in telemetry. |
| **Every visible control works** | A control that does nothing is a defect. If it cannot work yet, disable it visibly and say why. |

---

## 4. The design system

`crates/xeloxy-ui/src/assets/styles.css` is the single source of truth for
the visual language. It is organised as primitive tokens → semantic tokens →
component rules.

### 4.1 Use the tokens, do not invent values

```css
/* Good: the spacing scale, the radius scale, the type scale. */
.card {
  padding: var(--s-4);
  border-radius: var(--r-md);
  background: var(--surface-card);
  color: var(--text-primary);
  font-size: var(--fs-md);
}

/* Bad: a hex value and a hard-coded padding. */
.card {
  padding: 14px;
  border-radius: 11px;
  background: #18181c;
}
```

The scales you will use most:

| Scale | Tokens | Values |
| --- | --- | --- |
| Spacing | `--s-1` … `--s-10` | 4, 8, 12, 16, 20, 24, 32, 40 px (an 8 px grid) |
| Radius | `--r-xs` … `--r-pill` | 6, 8, 12, 16, 20, 999 px |
| Type | `--fs-2xs` … `--fs-3xl` | 11, 12, 13, 14, 15, 17, 20, 24 px |
| Control height | `--ctl-h-sm/md/lg` | 28, 32, 40 px |
| Layout | `--measure`, `--gutter` | 760 px reading column, 24 px gutter |

Both themes are first-class. If you hard-code a colour, the light theme
breaks. Use the semantic tokens and both themes follow.

### 4.2 The visual language in one paragraph

Dark by default. An ambient, gently lit background behind translucent
surfaces. Elevated layers (sidebar, header, composer, popovers, modals) use
backdrop blur; dense surfaces (cards, rows, tables) use a lighter translucent
gradient with a fine border and a soft shadow, so the GPU cost stays bounded
on the low-end cards the app supports. The accent (`--teal-300`) is used
sparingly: the brand mark, a toggle that is on, a focus ring, a selected dot,
avatar chips.

Read [`DESIGN_SYSTEM.md`](DESIGN_SYSTEM.md) for the full material model,
motion rules and the avatar integration rules.

### 4.3 Never load a remote asset

No remote font, script, image or stylesheet. Bundle the asset with its
licence, or use the system font. The app is local-first and the interface
does not get to break that rule.

---

## 5. How to add things

### 5.1 A new control on an existing screen

1. Draw it in the view module, with a `data-a` action and any arguments in
   `data-*` attributes.
2. Add the action to `modules/actions.js`.
3. If it changes what is on screen, call `render()` after the change — and
   after the `await`, if there is one.
4. If it needs data the backend has not sent, add it to `modules/api.js` and
   to `state`.

### 5.2 A new screen

1. Add `modules/views/<name>.js` exporting a function that returns markup.
2. Add the route to the `views` map in `modules/render.js`.
3. Add the navigation entry to `modules/views/shell.js`.
4. Set `state.view` from the action that opens it.
5. Add a smoke check for it in `tools/ui-smoke/smoke.js`.

### 5.3 A new modal

1. Add it to `modules/views/modals.js`, following the shape of the others.
2. Drive it from `state.modal` — the modal name, not a boolean per modal.
3. Close on Escape and on the overlay. The shell already handles the key; the
   modal handles its own overlay click.
4. On a narrow window it has to become a full-width sheet. The shell class
   does that — use the existing class rather than a new one.

### 5.4 A new icon

`modules/components/icons.js` holds the icon set. Icons are drawn for
XELOXY, not taken from another product. Add to that file; do not paste an
inline SVG into a view.

---

## 6. Accessibility and responsiveness

These are requirements, not polish.

| Requirement | The rule |
| --- | --- |
| Real controls | `<button>`, `<input>`, `<select>` — not a `<div>` with a click handler. |
| Every icon-only control | has an `aria-label` and a tooltip. |
| Focus | a visible focus ring on every focusable element. Never `outline: none` without a replacement. |
| State in text | a state is described by text as well as colour. Colour alone is never the signal. |
| Expanded state | `aria-expanded` on every chevron and disclosure. |
| Current page | `aria-current` on the active navigation item. |
| Touch target | at least 32 px. |
| One scroll region | one scroll container per view, never two. |

### The breakpoints

| Width | What changes |
| --- | --- |
| ≤ 1100 px | the avatar panel becomes the 72 px round tile |
| ≤ 800 px | the sidebar collapses to icons |
| very narrow | the sidebar becomes an overlay drawer with a menu button |
| ≤ 640 px | the minimum supported width — everything stacks, nothing scrolls sideways |

Test at **1920×1080, 1440×900, 1280×720, 1000×700, 800×600 and 640×480**,
at **100 %, 125 % and 150 %** scaling. The avatar tile must never cover the
composer, and a modal must never grow past the viewport.

---

## 7. How to prove it

A UI change is not done because it looks right in your window. It is done
because the evidence is in the pull request.

### 7.1 The gates

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
node --test tools/ui-smoke/*.test.mjs
```

The last one runs the interface modules in a plain Node process: the computer
controls, the disassembler table, the follow-up queue, the provider marks and
the sub-agent tracker. If your change touches one of those, its test file is
the right place for a new case.

### 7.2 The smoke suite needs the real shell

The smoke suite is not a unit test. It drives the **running desktop shell**
over the Chrome DevTools Protocol, because the failures this app has actually
had are quiet ones: a JavaScript error stops a module so no button works, a
renamed element id makes a render a silent no-op, and a control that is in
the markup but has no handler still looks finished in the source. None of
those show up in a Rust test.

```powershell
$env:XELOXY_HOME = "$PWD\.local\profiles\profile-smoke"
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222"
$env:WEBVIEW2_USER_DATA_FOLDER = "$PWD\.local\cache\webview2-smoke"
& "target\release\xeloxy-desktop.exe"
```

Then, in another shell:

```powershell
$env:XELOXY_SMOKE_PASSWORD = "the local profile password"   # only if the profile has one
node tools/ui-smoke/smoke.js
```

It prints one line per check and exits non-zero when one fails.

### 7.3 Screenshots

```powershell
node tools/ui-capture/capture.js --port 9222 --out docs/screenshots
```

The tool needs the shell running with the debugging port open, the same way
the smoke suite does. It prints the text of every screen beside the file it
wrote, so a capture can be checked without looking at it.

---

## 8. The acceptance checklist

A UI pull request is ready when every one of these is true.

- [ ] The change is drawn from the store into `#root`. No second draw path.
- [ ] Every new control has a `data-a` action and an entry in `actions.js`.
- [ ] Every action that awaits calls `render()` after the change.
- [ ] No invented state, no dummy data, no plausible-looking placeholder.
- [ ] Errors are one plain sentence with an action.
- [ ] The change uses the design tokens. No new hard-coded hex values.
- [ ] Both themes were looked at.
- [ ] Every icon-only control has an `aria-label`.
- [ ] Keyboard navigation reaches the new control and the focus ring is visible.
- [ ] The layout was checked at 1100 px, 800 px and 640 px.
- [ ] No console errors in the WebView2.
- [ ] A smoke check covers the new flow, and `node tools/ui-smoke/smoke.js` passes.
- [ ] Screenshots of the changed screens are in the pull request.
- [ ] `docs/UI_SPEC.md` and `docs/UI_DECISIONS.md` were updated if the change makes them wrong.

---

## 9. The traps

| Trap | What happens | How to avoid it |
| --- | --- | --- |
| An action awaits and forgets `render()` | the screen never updates; the button looks dead | rule 2.4 — draw after the wait |
| A second copy of the state | two screens disagree about the truth | read and write `state` only |
| A view inlines its own behaviour | the control cannot be tested or audited | `data-a` and `actions.js` |
| A hard-coded hex value | the light theme breaks | semantic tokens |
| A new scroll container | two scrollbars in one view | one scroll region per view |
| A modal wider than the viewport | it is cut off on a small window | use the existing shell class |
| A control added with no handler | it looks finished in the source and does nothing | every visible control works, is disabled with a reason, or is hidden |
| The avatar canvas leaves the document | it loses its WebGL context for good and is rebuilt every time | keep the avatar panel in the page and hide it, do not remove it |

---

## 10. Where to go next

| Document | What it answers |
| --- | --- |
| [`UI_SPEC.md`](UI_SPEC.md) | what each screen is for, screen by screen |
| [`DESIGN_SYSTEM.md`](DESIGN_SYSTEM.md) | the material model, the tokens, the motion rules |
| [`UI_DECISIONS.md`](UI_DECISIONS.md) | every interface decision, with the reason and the evidence |
| [`FRONTEND_BOUNDARY.md`](FRONTEND_BOUNDARY.md) | what the interface is allowed to know, and where the line is |
| [`BACKEND_GAP_MAP.md`](BACKEND_GAP_MAP.md) | every route the server exposes and what uses it |
| [`DATA_HONESTY.md`](DATA_HONESTY.md) | what the interface claims, and whether the claim is true |
