# OpenWork Desktop — Renderer UI Structure (Read-only REA)

Source of truth (read-only):
- CSS: `C:\Users\Sajjad\AppData\Local\Programs\@openworkdesktop\resources\app-dist\assets\app-CvzWWBmg.css` (444 KB, minified, Tailwind v4 + `dls-*` token layer)
- Bundle: `...\assets\app-wParlLfH.js` (5.7 MB, minified React/JS)
- Entry HTML: `...\app-dist\index.html`
- Lazy chunks: `workspace-file-tree-Bpcl4CE6.js`, `artifact-code-view-CDdhVc-E.js`, `artifact-text-editor-62AKfHQy.js`, `artifact-spreadsheet-editor-DVXARYUj.js`

The bundle embeds a full English i18n dictionary (2 344 key/value pairs) at roughly byte 634 642 → 784 527 of `app-wParlLfH.js`. Every user-visible string quoted below is either from that dictionary (`x("key")` call sites resolved against it) or is a literal in the code.

Notation: `className` strings are reproduced verbatim. `x("key")` = i18n lookup.

---

## 1. THE TOKEN LAYER

### 1.1 Theme switching

`document.documentElement.dataset.theme = "light" | "dark"`.
`<body class="bg-dls-surface text-dls-text mac:bg-transparent">` (mac variant of `bg-dls-surface` is transparent).

CSS blocks, in order of appearance in the stylesheet:

| Block | Purpose |
|---|---|
| `:root{--amber-1:…}` | full light **hex** palette (32 colour ramps × 12 steps + 12 alpha steps) |
| `@supports (color:color(display-p3 …)){…}` | the same light palette in `display-p3` |
| `[data-theme=dark]{--amber-1:…}` | full dark **hex** palette |
| dark `display-p3` block | the same dark palette in `display-p3` |
| `:root{color-scheme:light;--dls-* …}` | the **DLS semantic token layer** (light) + shadcn-style semantic vars |
| `[data-theme=dark]{color-scheme:dark;--dls-* …}` | the DLS semantic token layer (dark) |
| `.dark,[data-theme=dark]{--background:…}` | shadcn-style semantic vars, dark values |

### 1.2 The `--slate-N` scale (the app's only greys)

**Light (hex, `:root`)**

| step | hex | display-p3 |
|---|---|---|
| `--slate-1` | `#fcfcfd` | `color(display-p3 .988 .988 .992)` |
| `--slate-2` | `#f9f9fb` | `color(display-p3 .976 .976 .984)` |
| `--slate-3` | `#f0f0f3` | `color(display-p3 .94 .941 .953)` |
| `--slate-4` | `#e8e8ec` | `color(display-p3 .908 .909 .925)` |
| `--slate-5` | `#e0e1e6` | `color(display-p3 .88 .881 .901)` |
| `--slate-6` | `#d9d9e0` | `color(display-p3 .85 .852 .876)` |
| `--slate-7` | `#cdced6` | `color(display-p3 .805 .808 .838)` |
| `--slate-8` | `#b9bbc6` | `color(display-p3 .727 .733 .773)` |
| `--slate-9` | `#8b8d98` | `color(display-p3 .547 .553 .592)` |
| `--slate-10` | `#80838d` | `color(display-p3 .503 .512 .549)` |
| `--slate-11` | `#60646c` | `color(display-p3 .379 .392 .421)` |
| `--slate-12` | `#1c2024` | `color(display-p3 .113 .125 .14)` |

**Dark (hex, `[data-theme=dark]`)**

| step | hex | display-p3 |
|---|---|---|
| `--slate-1` | `#111113` | `color(display-p3 .067 .067 .074)` |
| `--slate-2` | `#18191b` | `color(display-p3 .095 .098 .105)` |
| `--slate-3` | `#212225` | `color(display-p3 .13 .135 .145)` |
| `--slate-4` | `#272a2d` | `color(display-p3 .156 .163 .176)` |
| `--slate-5` | `#2e3135` | `color(display-p3 .183 .191 .206)` |
| `--slate-6` | `#363a3f` | `color(display-p3 .215 .226 .244)` |
| `--slate-7` | `#43484e` | `color(display-p3 .265 .28 .302)` |
| `--slate-8` | `#5a6169` | `color(display-p3 .357 .381 .409)` |
| `--slate-9` | `#696e77` | `color(display-p3 .415 .431 .463)` |
| `--slate-10` | `#777b84` | `color(display-p3 .469 .483 .514)` |
| `--slate-11` | `#b0b4ba` | `color(display-p3 .692 .704 .728)` |
| `--slate-12` | `#edeef0` | `color(display-p3 .93 .933 .94)` |

### 1.3 Other colour ramps present

32 ramps, each with steps 1–12 and alpha steps `a1`–`a12`:
`amber, blue, bronze, brown, crimson, cyan, gold, grass, gray, green, indigo, iris, jade, lime, mauve, mint, olive, orange, pink, plum, purple, red, ruby, sage, sand, sky, slate, teal, tomato, violet` (+ `yellow` in the dark block).

Values actually consumed by the app (light / dark):

| ramp | 9 | 10 | 11 | 12 |
|---|---|---|---|---|
| red (destructive) | `#e5484d` / `#e5484d` | `#dc3e42` / `#ec5d5e` | `#ce2c31` / `#ff9592` | `#641723` / `#ffd1d9` |
| amber (warning) | `#ffc53d` / `#ffc53d` | `#ffba18` / `#ffd60a` | `#ab6400` / `#ffca16` | `#4f3422` / `#ffe7b3` |
| blue | `#0090ff` / `#0090ff` | `#0588f0` / `#3b9eff` | `#0d74ce` / `#70b8ff` | `#113264` / `#c2e6ff` |
| green | `#30a46c` / `#30a46c` | `#2b9a66` / `#33b074` | `#218358` / `#3dd68c` | `#193b2d` / `#b1f1cb` |
| sky | `#7ce2fe` / `#7ce2fe` | `#74daf8` / `#a8eeff` | `#00749e` / `#75c7f0` | `#1d3e56` / `#c2f3ff` |
| violet | `#6e56cf` / `#6e56cf` | `#654dc4` / `#7d66d9` | `#6550b9` / `#baa7ff` | `#2f265f` / `#e2ddfe` |
| indigo | `#3e63dd` / `#3e63dd` | `#3358d4` / `#5472e4` | `#3a5bc7` / `#9eb1ff` | `#1f2d5c` / `#d6e1ff` |
| purple | `#8e4ec6` / `#8e4ec6` | `#8347b9` / `#9a5cd0` | `#8145b5` / `#d19dff` | `#402060` / `#ecd9fa` |
| teal | `#12a594` | `#0d9b8a` | `#008573` | `#0d3d38` |
| cyan | `#00a2c7` | `#0797b9` | `#107d98` | `#0d3c48` |
| orange | `#f76b15` | `#ef5f00` | `#cc4e00` | `#582d1d` |
| lime | `#bdee63` | `#b0e64c` | `#5c7c2f` | `#37401c` |

Tailwind-native `--color-*` overrides (oklch) in `@layer theme`:
`--color-orange-400/600`, `--color-amber-100/300/500/600`, `--color-emerald-50/100/300/400/500/600/700`, `--color-sky-300`, `--color-slate-700`, `--color-gray-100`, `--color-neutral-800`, `--color-black`, `--color-white`, `--color-red-11: var(--red-11)`.

### 1.4 Every `--dls-*` variable

**Colour** — identical in light and dark except where noted.

```
--dls-surface        : var(--slate-1)
--dls-sidebar        : var(--slate-2)
--dls-app-bg         : var(--slate-1)
--dls-background     : var(--slate-1)
--dls-canvas         : var(--slate-2)
--dls-surface-muted  : var(--slate-3)
--dls-border         : #f3f4f6   (light)  |  #262626   (dark)
--dls-accent         : #011627   (both)
--dls-accent-hover   : #000      (light)  |  #0a2540   (dark)
--dls-accent-fg      : #fff
--dls-accent-rgb     : 1 22 39
--dls-secondary-rgb  : 96 100 108 (light)  |  176 180 186 (dark)
--dls-text-primary   : var(--slate-12)
--dls-text-secondary : var(--slate-11)
--dls-hover          : var(--slate-3)
--dls-active         : var(--slate-5)
```

**Radius**
```
--dls-radius    : 16px      (light only; not redeclared in dark)
--dls-radius-lg : 24px      (light only)
```

**Shadow**
```
--dls-shell-shadow : 0 10px 30px #0f172a0f   (light)
                    | 0 18px 48px #00000052   (dark)
--dls-card-shadow  : 0 8px 24px #0f172a0d    (light)
                    | 0 14px 36px #0000003d   (dark)
```

There are **no** `--dls-*` spacing, font, size, or motion variables. Spacing is Tailwind (`--spacing: .25rem`), typography is Tailwind, motion is Tailwind/`--default-transition-*`.

**Shadcn-style semantic vars** (set next to the DLS block, used by the many `bg-muted`, `text-muted-foreground`, `border-border`, `ring-ring` classes):

| var | light | dark |
|---|---|---|
| `--background` / `--foreground` | `var(--slate-1)` / `var(--slate-12)` | same |
| `--card` / `--card-foreground` | `var(--slate-1)` / `var(--slate-12)` | `var(--slate-2)` / `var(--slate-12)` |
| `--popover` / `--popover-foreground` / `--popover-border` | `var(--slate-1)` / `var(--slate-12)` / `var(--slate-5)` | `var(--slate-2)` / `var(--slate-12)` / `var(--slate-5)` |
| `--primary` / `--primary-foreground` | `var(--blue-9)` / `white` | `var(--blue-10)` / `var(--slate-12)` |
| `--secondary` / `--secondary-foreground` | `var(--slate-3)` / `var(--slate-12)` | same |
| `--muted` / `--muted-foreground` | `var(--slate-3)` / `var(--slate-11)` | `var(--slate-3)` / `var(--slate-10)` |
| `--accent` / `--accent-foreground` | `var(--slate-3)` / `var(--slate-12)` | same |
| `--destructive` | `var(--red-9)` | same |
| `--warning` | `var(--amber-11)` | same |
| `--border` | `var(--slate-5)` | `var(--slate-3)` |
| `--input` | `var(--slate-6)` | same |
| `--ring` | `var(--slate-8)` | `var(--slate-8)` (dark value `#5a6169`) |
| `--chart-1..5` | `sky-9, blue-9, indigo-9, violet-9, purple-9` | same |
| `--radius` | `.45rem` | `.45rem` |
| `--sidebar` / `--sidebar-foreground` | `var(--slate-2)` / `var(--slate-12)` | same |
| `--sidebar-primary` / `--sidebar-primary-foreground` | `var(--blue-9)` / `white` | `var(--blue-9)` / `var(--slate-12)` |
| `--sidebar-accent` / `--sidebar-accent-foreground` | `var(--slate-3)` / `var(--slate-12)` | same |
| `--sidebar-border` | `var(--slate-6)` | same |
| `--sidebar-ring` | `var(--slate-8)` | same |

### 1.5 Font stacks

```
--font-sans : -apple-system, BlinkMacSystemFont, system-ui, ui-sans-serif, "Segoe UI", Roboto, "Helvetica Neue", Arial, sans-serif
--font-mono : ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Liberation Mono", "Courier New", monospace
```
Base layer (verbatim):
```css
html { font-size: var(--openwork-font-size,16px) }
body { color: var(--dls-text-primary);
       -webkit-font-smoothing: antialiased; -moz-osx-font-smoothing: grayscale; margin: 0;
       font-family: -apple-system,BlinkMacSystemFont,system-ui,ui-sans-serif,Segoe UI,Roboto,Helvetica Neue,Arial,Noto Sans,Apple Color Emoji,Segoe UI Emoji;
       font-size: 13px; line-height: 1.5 }
```
Bundled web fonts (loaded but not the default body stack): `Geist` (latin / latin-ext / cyrillic woff2) and `IBM Plex Sans Variable` (latin, latin-ext, cyrillic, greek, vietnamese).

### 1.6 Type scale (size → where it is used)

Tailwind `text-*` tokens available: `--text-xs .75rem`, `--text-base 1rem`, `--text-lg 1.125rem`, `--text-xl 1.25rem`, `--text-2xl 1.5rem`, `--text-4xl 2.25rem`, `--text-5xl 3rem`, plus `--text-sm` (resolved `0.8125rem`).

Most of the app uses **arbitrary** sizes rather than the named scale. Observed, with the class that produces it:

| size | class | used for |
|---|---|---|
| 30px / 38px | `text-[30px] leading-[38px] sm:text-[38px] sm:leading-[46px]` | welcome + sign-in H1 |
| 19px | `text-[19px] leading-tight tracking-tight` | update dialog title |
| 15px | `text-[15px] font-semibold tracking-tight` | app name in the welcome/sign-in logo row |
| 15px | `text-[15px] font-medium tracking-[-0.4px]` | sidebar brand / workspace title |
| 15px | `text-[15px] leading-[23px] text-muted-foreground` | welcome subtitle |
| 13px | `text-[13px]` | session-header `<h1>` title (also `text-base leading-6` when a header-actions slot exists) |
| 13px | `text-[13px] text-sidebar-foreground…` (const `aBe`) | sidebar session rows, sidebar nav items |
| 13px | `text-[13px] text-muted-foreground` | "Show N more" button, composer agent/model buttons |
| 12px | `text-[12px] text-dls-secondary` | header breadcrumb, busy hints, composer model text |
| 12px | `text-[12px] font-medium text-gray-11` | "Progress · N/M" todo header |
| 11px | `text-[11px] font-light text-muted-foreground` (const `d9`) | sidebar section labels ("Workspaces", "Pinned") |
| 10px | `text-[10px] font-semibold uppercase tracking-[0.08em] text-amber-11` | "Beta" badge |
| 10px | `text-[10px] font-medium uppercase tracking-wide` | skill / MCP pill in the slash-command popup |
| 10.5px | `text-[10.5px] leading-tight` | sidebar footer secondary line (account status) |
| 9px | `text-[9px]` | smallest labels |
| 13px | base body | `body { font-size: 13px; line-height: 1.5 }` |
| 11px | `text-xs` (0.75rem) → but `text-[11px]` is used instead | mono/dense rows |

Weights: `--font-weight-light 300`, `normal 400`, `medium 500`, `semibold 600`.
Tracking: `--tracking-tight -.025em`, `normal 0`, `wide .025em`, `wider .05em`, `widest .1em`.

### 1.7 Radii

Tailwind radius scale is driven by `--radius: .45rem` (7.2 px):

| class | formula | px |
|---|---|---|
| `rounded-sm` | `--radius * .6` | 4.32 |
| `rounded-md` | `--radius * .8` | 5.76 |
| `rounded-lg` | `--radius` | 7.2 |
| `rounded-xl` | `--radius * 1.4` | 10.08 |
| `rounded-2xl` | `--radius * 1.8` | 12.96 |
| `rounded-3xl` | `--radius * 2.2` | 15.84 |
| `rounded-4xl` | `--radius * 2.6` | 18.72 |

Hard-coded DLS radii used in components: `rounded-[18px]` (composer card), `rounded-[20px]` (composer drop overlay / command popup), `rounded-[16px]` (popup rows, `Kxe` path chips), `rounded-[15px]` (update dialog), `rounded-[7px]` (update dialog buttons), `rounded-2xl` (model picker panel).

Custom utility classes in the stylesheet:
```css
.ow-soft-card       { border:1px solid var(--dls-border); background:var(--dls-surface); box-shadow:var(--dls-card-shadow); border-radius:1.5rem }
.ow-soft-card-quiet { border:1px solid var(--dls-border); background:var(--dls-sidebar); border-radius:1.5rem }
```

### 1.8 Borders, focus ring, motion

**Borders** — `border { border-style: var(--tw-border-style); border-width: 1px }`. Everything is 1 px except the composer drop overlay (`border-2 border-dashed`). Sides used: `border-b` (header, separators), `border-t` (sidebar footer, todo panel), `border-s` (tool-step rail, i.e. border-inline-start), `border-l`, `border-r`.

**Focus ring** — `--ring: var(--slate-8)`; the app uses `focus-visible:ring-2 focus-visible:ring-ring` (2 px solid ring + `--tw-ring-offset-width` 0). Also `focus-visible:ring-3 focus-visible:ring-ring/30` on the composer "+" button.

**Motion**
```
--default-transition-duration   : .15s
--default-transition-timing-function : cubic-bezier(.4, 0, .2, 1)
--ease-out  : cubic-bezier(0, 0, .2, 1)
--ease-in-out : cubic-bezier(.4, 0, .2, 1)
```
Component-level durations observed in class strings:
- sidebar width: `transition-[width] duration-180 ease-out`, collapsed `duration-120`
- collapsible panels (reasoning, tool details): `transition-[height] duration-150 ease-out`
- composer card: `transition-all`
- sidebar session rows: `transition-[padding,background-color] duration-75`
- sidebar chevrons: `transition-transform duration-200`
- workspace chevron: `transition-transform duration-150`
- notification badge / technical-details toggle: `transition-opacity duration-150`
- `.ow-dot-ticker`: `animation: 1.4s cubic-bezier(.4,0,.2,1) infinite`
- `.ow-dot-matrix-dot`: `animation-duration: .72s; animation-timing-function: step-end`
- `@keyframes progress-shimmer`, `ow-text-shimmer`, `ow-dot-matrix-{a..g}`
- `@media (prefers-reduced-motion: reduce)` overrides exist for `ow-text-shimmer`, `ow-dot-ticker`, `ow-dot-matrix-dot`, accordion.

---

## 2. THE SHELL LAYOUT

### 2.1 Overall frame

```
<div data-slot="sidebar-wrapper" style="--sidebar-width:16rem; --sidebar-width-icon:3rem"
     class="group/sidebar-wrapper flex min-h-svh w-full has-data-[variant=inset]:bg-sidebar">
  <div data-slot="sidebar" data-sidebar="sidebar" class="…">   ← LEFT SIDEBAR
  <div data-chat-viewport class="flex h-full min-h-0 flex-col bg-[radial-gradient(circle_at_top,rgba(74,111,255,0.12),transparent_42%),var(--app-bg,#0b1020)] text-dls-text max-lg:fixed max-lg:inset-x-0 max-lg:top-[var(--chat-viewport-top,0px)] max-lg:h-[var(--chat-viewport-height,100dvh)] max-lg:overflow-hidden mac:bg-transparent">
     <header data-session-header …>                            ← TOP BAR
     <main>                                                    ← MAIN CONTENT
  </div>
</div>
```

Left sidebar geometry (constants in the bundle):
```
jZt = "16rem"                      // --sidebar-width  → 256 px
OZt = "3rem"                       // --sidebar-width-icon → 48 px
NZt = "min(20rem, 100vw)"          // mobile sheet width
```
Sidebar primitives: `data-slot="sidebar-gap"` (`w-(--sidebar-width) bg-transparent transition-[width] duration-180 ease-out`) and `data-slot="sidebar-container"` (`fixed inset-y-0 z-10 h-svh w-(--sidebar-width) transition-[left,right,width] duration-180 ease-out`, `data-[side=left]:left-0`, `group-data-[collapsible=offcanvas]:left-[calc(var(--sidebar-width)*-1)]`), containing `data-slot="sidebar-inner"` (`flex size-full flex-col bg-sidebar`).
Sidebar root class: `b9e` → `collapsible:"offcanvas"`, `className:"border-e-0 group-data-[side=left]:border-e-0 mac:**:data-[sidebar=sidebar]:bg-transparent"`.

### 2.2 Left sidebar — exact vertical order

The sidebar body is `WJt` → renders, in DOM order:

1. **Titlebar row** — `tXt`
   ```html
   <div data-sidebar-titlebar class="window-titlebar mac-window-controls-inset flex shrink-0 items-center gap-1 px-2 titlebar-drag">
     <button data-sidebar-toggle="sidebar" data-testid="sidebar-sidebar-toggle"
             class="size-8! rounded-lg text-muted-foreground transition-colors hover:bg-muted titlebar-no-drag"
             title="Toggle sidebar (⌘B / Ctrl+B)">…</button>
     <div class="ml-auto flex gap-0.5 titlebar-no-drag" role="group" aria-label="Conversation history controls">
        <button … aria-label="Back in conversation history" data-conversation-history-control="back">…</button>
        <button … aria-label="Forward in conversation history" data-conversation-history-control="forward">…</button>
     </div>
   </div>
   ```
   The toggle shortcut: `Meta+B` on mac, `Control+B` elsewhere.

2. **Brand row**
   ```html
   <div class="flex shrink-0 items-center pr-2 titlebar-drag">
     <!-- org logo variant -->
     <div data-testid="brand-logo" class="flex h-14 min-w-0 flex-1 items-center px-3 pb-3 pt-2 mac:pt-0">
       <img src="{orgLogo}" alt="Organization logo" class="max-h-9 w-auto max-w-[min(140px,100%)] object-contain object-left"/>
     </div>
     <!-- default variant -->
     <div data-sidebar-brand class="flex h-11 min-w-0 flex-1 items-center gap-1.5 pl-4 pr-1">
       <img src="/openwork-sidebar-mark.svg" alt="" class="size-5 shrink-0 object-contain dark:invert"/>
       <span class="truncate text-[15px] font-medium tracking-[-0.4px]" title="{workspaceName}">{workspaceName}</span>
     </div>
     <!-- right side of the same row -->
     <O9e onOpenSessionSearch={…}/>   <!-- search + notification bell -->
   </div>
   ```
   `O9e` = `data-sidebar-actions` `class="flex shrink-0 items-center gap-0.5 titlebar-no-drag"` containing:
   - search icon button — `aria-label = x("workspace_list.search_sessions")` = **"Search sessions"**, shortcut `⌘⇧F` / `Ctrl+Shift+F`, tooltip `"Search sessions (⌘⇧F)"`.
   - notification bell (`j9e`) — `data-notification-bell`, `title/aria-label = x("activity.title")` = **"Activity"** (or `x("activity.bell_unread")` = **"Activity, {count} unread"** when unread), unread dot `data-notification-unread` `absolute right-1 top-1 size-1.5 rounded-full bg-sidebar-primary`. Panel: `data-notification-panel`, `max-w-[calc(100vw-1rem)] rounded-xl p-0`, width `w-95` or `w-85`.

3. **New session + primary nav** — `w9e` group, `className:"mb-0 mt-2"`
   1. **New session** — `data-sidebar-new-chat`, `aria-label = x("session.new_task")` = **"New session"**, shortcut `Meta+N` / `Ctrl+N`, with a trailing `<kbd class="ml-auto font-sans text-[11px] text-sidebar-foreground/50 max-lg:hidden pointer-coarse:hidden">⌘N / Ctrl+N</kbd>`; icon `size-4`; label in `span.flex-1.truncate`.
   2. **Dashboard** — `JI` nav item, `label:"Dashboard"` (hard-coded literal), icon `by`.
   3. **Automations** — `JI` nav item, `label:"Automations"`, icon `dJ`; when `automationsNeedAttention` an amber dot is appended: `data-automations-attention-indicator` `ml-auto size-3.5 shrink-0 text-warning`, `aria-label="An Automation needs attention"`.
   4. **Calendar** — `JI` nav item, `label:"Calendar"`, icon `IV`.
   5. **Library** — `JI` nav item, `label = x("settings.tab_extensions")` = **"Library"**, icon `K7`.
   6. `e.mobileChatActions` (mobile only).

   `JI` markup: `aria-current="page"` when active, `tooltip` = label, wrapper `class="text-sidebar-foreground/70"`, icon `size-4`, label `<span>`.

4. **Scrollable content** — `data-slot="sidebar-content"` `data-sidebar="content"`
   `class="no-scrollbar flex min-h-0 flex-1 flex-col gap-0 overflow-x-hidden overflow-y-auto [overflow-anchor:none] [--radius:var(--radius-md)] group-data-[collapsible=icon]:overflow-hidden"`, containing in order:
   1. `DJt` (draft / pending-conversation slot).
   2. **Pinned sessions** — `data-global-pinned-sessions` `class="pb-0 pt-4"`; header row `flex h-6 items-center pe-2 ps-2.5` with label `x("session_management.pinned")` = **"Pinned"**.
   3. **Workspaces header** — `group/workspaces-header flex h-6 shrink-0 items-center mt-4` with `class="mx-2 ps-2.5 pe-2"` and a `span` of class `d9` = **"Workspaces"** (`x("workspace_list.title")`); plus an "Add workspace" icon button (`aria-label = x("workspace_list.add_workspace")` = **"Add workspace"**) shown only in developer mode.
   4. **Workspace / session groups** — reorderable list `Pte` `class="flex flex-col gap-0.5"`, one `HJt` group per workspace:
      - Workspace header row `KJt` → `group-hover/workspace-header:bg-sidebar-accent`, `h-10`; title button `data-sidebar-workspace-title` (drag handle) with the workspace avatar (`kJt`) + name + status label; a chevron `group/expand-collapse-button` (`aria-label = x("sidebar.collapse")` = **"Collapse"** / `x("sidebar.expand")` = **"Expand"**) at `absolute right-2 top-1/2 z-10 size-5`; hover-only action cluster `data-workspace-actions` at `absolute right-8 top-1/2 z-10` with `data-workspace-new-task` (new session in this workspace) and a workspace-options menu.
      - Session group headers (`uBe`): `data-session-group`, `role="button"`, `class="group/separator flex h-8 w-full items-center gap-2 rounded-md pe-2 text-left transition-colors hover:bg-sidebar-accent/50"`, `paddingInlineStart: c9(0)` = 12 px, chevron `size-3.5` rotating 90° when open, label in class `d9`, count badge `ml-auto text-[10px] tabular-nums text-muted-foreground/70`.
      - Session rows (`zj`): `data-sidebar-session-id`, `data-sidebar-session-workspace-id`; wrapper `aBe` = `relative h-8 rounded-md transition-[padding,background-color] duration-75 pe-2.5 … text-[13px] text-sidebar-foreground…`; indent = `c9(depth)` = `12 + depth*16` px via `paddingInlineStart`.
      - Status dot (`dBe`/`LJt`): `data-session-attention-indicator` `size-2 shrink-0 rounded-full`, colour `#E8933A` (needs attention) / `#2FBE54` (unread); `title`/`aria-label` from `x("workspace_list.session_needs_attention")` = **"Needs your action"**, `x("workspace_list.session_unread")` = **"Unread result"**, `x("workspace_list.session_streaming")` = **"Session streaming"**, `x("workspace_list.session_active")` = **"Session active"**.
      - Draft badge: `x("workspace_list.new_task_draft")` = **"Draft"**.
   5. **"Show N more"** — `Cre`, rendered when there are more sessions than the preview count:
      ```html
      <li data-slot="sidebar-menu-sub-item" class="group/menu-sub-item relative">
        <a class="flex h-8 min-w-0 items-center gap-2 rounded-md px-2.5 text-[13px] text-muted-foreground hover:bg-sidebar-accent …"
           style="padding-inline-start: 12px">
          <span aria-hidden="true" class="…"></span>
          <span class="truncate">Show {count} more</span>
        </a>
      </li>
      ```
      Label: `x("workspace_list.show_more",{count})` = **"Show {count} more"** (count capped at 6, `const U_=6`); fallback `x("workspace_list.show_more_fallback")` = **"Show more"**.
   6. **Archived sessions** — `data-global-archived-sessions` `class="mt-4 pb-1 pt-0"`, collapsible group.

5. **Profile footer** — `DZt`
   ```html
   <div class="border-t border-sidebar-border/60 p-1.5 pe-0">
     <div class="flex w-full items-center gap-1">
       <button data-testid="account-status-menu" data-runtime-state="…" data-connect-state="…"
               class="flex min-w-0 flex-1 items-center gap-2 rounded-lg ps-1.5 pe-2 py-1.5 text-left transition-colors hover:bg-sidebar-accent max-lg:min-h-11"
               aria-label="{name} — account and status">
         <span class="flex size-6 shrink-0 items-center justify-center rounded-full bg-primary/15 text-[10px] font-semibold text-primary">AB</span>
         <span class="min-w-0 flex-1">
           <span class="block truncate text-[12px] font-medium text-sidebar-foreground">{name}</span>
           <span class="block truncate text-[10.5px] leading-tight text-muted-foreground">{status}</span>
         </span>
       </button>
       …dropdown…
     </div>
   </div>
   ```
   Name falls back to **"OpenWork Cloud"** / **"Sign in"** / **"Restoring your session"**; the second line is **"Sync with OpenWork Cloud"**. The dropdown exposes **"Open OpenWork docs"**, **"Send feedback"**, **"Open settings from the account menu"**, plus sign-in / sign-out / paste-sign-in-code.

6. **Resize handle** — `y9e`, `data-slot="sidebar-rail"`, `class="absolute inset-y-0 z-20 hidden w-4 …"`, `aria-label = x("session.resize_workspace_column")` = **"Resize workspace column"**.

### 2.3 Top bar (`data-session-header`)

```html
<header data-session-header data-sidebar-hidden="…"
        class="window-titlebar flex shrink-0 items-center justify-between gap-3 border-b border-border bg-dls-surface px-3 electron:titlebar-drag @container/titlebar lg:px-4 mac:bg-transparent
               {mainContentHeaderActionsRef ? "min-h-13" : "lg:pr-1"}
               {primarySurface!=="flat" && "lg:border-b-0"}">
```
- **Height**: driven by content; `min-h-13` (3.25 rem) when a header-actions slot is present, otherwise auto (~40 px titlebar). Window titlebar metrics live in CSS: `--window-titlebar-height: 40px` (48 px + `--window-controls-left: 88px` on macOS when not fullscreen).
- **Border**: `border-b border-border` (1 px, `--border` = slate-5 light / slate-3 dark); suppressed (`lg:border-b-0`) on "flat" surfaces (Activity, Automations, Calendar, Dashboard).
- **Background**: `bg-dls-surface` (slate-1); `mac:bg-transparent`.

**Left group** — `div.flex.min-w-0.items-center.gap-3`:
1. Sidebar toggle + search + bell (component `nXt`) — only when the sidebar is visible.
2. Optional **"Back to parent chat"** button (`data-parent-session-back`), `aria-label="Back to {title}"`, class `h-6 shrink-0 cursor-pointer gap-1 rounded-lg px-1.5 text-[12px] text-gray-10 transition-colors hover:bg-muted hover:text-foreground titlebar-no-drag`.
3. **Title** — `<h1 data-session-header-title class="truncate font-medium text-dls-text {…}"` with `text-[13px]` (or `text-base leading-6` when a header-actions slot exists). Content priority: `e.primaryTitle` → `e.mainContentTitle` → `x("session.create_or_connect_workspace")` = **"Create or connect a workspace"** → `x("session.default_title")` = **"New session"**.
4. **Workspace breadcrumb** — `span.hidden.min-w-0.shrink-0.items-center.gap-1.5.text-[12px].text-dls-secondary.lg:flex` `data-session-header-workspace`:
   ```html
   <span aria-hidden="true">·</span>   <!-- U+00B7 MIDDLE DOT -->
   <span class="max-w-40 truncate">{workspaceName}</span>
   ```
   Only shown when there is no primary/main title.
5. Developer-mode `headerStatus` and `busyHint`, both `hidden text-[12px] text-dls-secondary lg:inline`.

**Right group** — `div.flex.shrink-0.items-center.gap-1.5.text-gray-10.titlebar-no-drag`, in order:
1. Update-available chip (`u9e`) — `data-update-button`, `h-7 gap-1.5 rounded-lg border border-foreground/[0.06] bg-foreground/[0.04] px-2.5 text-xs font-medium`, label `x("settings.update_restart_button")`. Opens a dialog `max-w-[340px] rounded-[15px] border border-border p-6`.
2. **"Find in conversation"** icon button (`lg:inline-flex`), `aria-label="Find in conversation"`, shortcut `⌘F` / `Ctrl+F`.
3. Cloud sign-in button (only when signed out) — `variant="secondary" size="sm" class="hidden lg:inline-flex"`, `x("den.signin_title")` = **"Sign in to OpenWork Cloud"**.
4. **More actions** dropdown trigger (`lg:hidden`), `aria-label="More actions"`; menu `w-56` with items **"Find in conversation"**, **"Files"** (`"Files (N)"` when there are files), **"Sign in"**.
5. Developer-mode-only **"Reset notifications"** ghost button.

### 2.4 Right rail / side panel

There is **no fixed vertical icon rail** in the session view. Instead there are three resizable panels, all from one store (`openwork.workspace-shell.*` localStorage keys):

| panel | width |
|---|---|
| workspace left column | default **260 px**, min 220, max 600 (`JMe=260, XL=220, JL=600`) |
| session workbench primary pane | resizable, `minSize` **320 px** (`data-workbench-pane="primary"`) |
| session workbench secondary pane (side chat) | resizable, `minSize` **320 px** (`data-workbench-pane="secondary"`) |
| **workspace right sidebar** | collapsed **72 px** (`BMt=72`), expanded **520 px** (`e5e=520`), min 320 (`Wte=320`), max 960 (`ez=960`) — `Nfn({expandedRightWidth:520, minRightWidth:320})` |

The right **side panel** inside a session is a single expandable region opened by state `sidePanelState[sessionId]`, whose value is `"panel"` or `"browser"`. It is opened from the header (**"Files"** menu item) or from artifact links (`Me("panel")`). Its contents are the file tree (`workspace-file-tree-Bpcl4CE6.js`, lazily imported as `Zln`, width `w-40 shrink-0 border-r border-border bg-muted/20`), an artifact preview (code / text / sheet / markdown / HTML / image / PDF viewers, lazily imported chunks), or the built-in browser. It is closed by the `openwork-close-right-pane` window event.

The **Terminal** is not a rail: it is a bottom drawer —
```html
<section class="flex h-full min-h-0 flex-col border-t border-border bg-[#0b0d12] text-white" aria-label="Terminal">
  <header class="flex h-9 shrink-0 items-center justify-between border-b border-white/10 bg-black/35 px-3 text-xs">
    <div class="min-w-0 truncate text-white/75">Terminal · {workspace}</div>
    <button … aria-label="Hide terminal">…</button>
  </header>
  <div class="min-h-0 flex-1 px-2 py-1 [&_.xterm]:h-full"></div>
</section>
```

### 2.5 Main content area

- **Chat viewport**: `data-chat-viewport` — `flex h-full min-h-0 flex-col bg-[radial-gradient(circle_at_top,rgba(74,111,255,0.12),transparent_42%),var(--app-bg,#0b1020)] text-dls-text … mac:bg-transparent`.
- **Empty / chat-first state** (no session): `mx-auto max-w-[800px] px-6 max-lg:h-full max-lg:min-h-0 max-lg:w-full max-lg:px-0 max-lg:pt-0 {isEmpty ? "pt-20" : "pt-10"}`.
- **Empty chat hero** (session exists, no messages): `data-chat-empty-hero` — `mx-auto flex w-full max-w-[640px] flex-col gap-6 px-4 max-lg:h-full … sm:px-6`.
  - greeting `data-empty-greeting` → `<h2 class="text-lg font-medium tracking-tight text-foreground">What do you need done?</h2>`
  - `data-empty-composer-dock` → the composer
  - `data-empty-suggestions` → `grid gap-2 sm:grid-cols-2` of suggestion chips (`min-h-10 items-center rounded-xl bg-background px-3 py-2 text-foreground hover:border-foreground/20 hover:bg-muted/60 max-lg:min-h-11`)
  - provider CTA card when no provider is connected: `rounded-xl border border-blue-7/50 bg-blue-2/40 p-3.5` with "Connect a model provider" / "Add an API key for Anthropic, OpenAI, Google, or other providers so tasks can run."
- **Message column width**: `max-w-3xl` (768 px) with `px-2 md:px-10`.
- **Loading skeleton**: `px-6 py-14` with `mx-auto max-w-2xl space-y-6` and rounded `rounded-2xl border border-dls-border bg-dls-hover/40 p-4` cards.

---

## 3. THE SCREENS

Route table (from the router in the bundle; `a.jsx(dl,{path:"…",element:a.jsx(Sa,{id:"…",children:a.jsx(Hf,{})})})`):

| path | route id |
|---|---|
| `/signin` | `SigninRoute` → `BAt` |
| `/onboarding` | `OrgOnboarding` → `gRt` |
| `/welcome` | `WelcomeRoute` → `ikn` (redirects to `/session` when already onboarded) |
| `/session` | `SessionRoute` |
| `/session/:sessionId` | `SessionRoute` |
| `/workspace/:workspaceId/session` | `SessionRoute` |
| `/workspace/:workspaceId/session/:sessionId` | `SessionRoute` |
| `/automations` | `AutomationsRoute` |
| `/calendar` | `CalendarRoute` |
| `/activity` | `ActivityRoute` |
| `/apps` | `AppsRoute` |
| `/apps/:appId` | `AppPreviewRoute` |
| `/dashboard` | `DashboardRoute` |
| `/dashboard/apps/:appId` | `DashboardAppRoute` |
| `/extensions/*` | `SessionRoute` (Library surface) |
| `/workspace/:workspaceId/extensions/*` | `SessionRoute` |
| `/settings/*` | `SettingsRoute` |
| `/workspace/:workspaceId/settings/*` | `SettingsRoute` |
| `/` | `SessionRoute` (root) |

The shell picks a "primary slot" by route and sets the header title accordingly:
`primaryTitle = activity ? "Activity" : dashboard ? "Dashboard" : automations ? "Automations" : calendar ? "Calendar" : appsDashboard ? "Dashboard" : undefined`
`primarySurface = "flat"` for Activity / Automations / Calendar / Dashboard (so the header loses its bottom border).

### 3.1 `/` and `/session`, `/session/:sessionId`, `/workspace/:workspaceId/session…` — the chat session

- **Regions**: persistent header (above), chat viewport, transcript (max-w-3xl column), sticky composer, optional split "side chat" pane, optional side panel, optional bottom terminal, optional todo-progress panel.
- **Page title**: `x("session.default_title")` = **"New session"** until a title is generated; `x("session.create_or_connect_workspace")` = **"Create or connect a workspace"** when no workspace is selected.
- **Empty states**
  - `x("session.connect_model_to_start")` = **"Connect a model to get started"**
  - `x("session.select_or_create_session")` = **"Select or create a session to get started."**
  - `x("session.loading_detail")` = **"Pulling in the latest messages for this task."**
  - `x("session.still_loading_title")` = **"Still loading…"** / `x("session.still_loading_detail")` = **"Getting your workspace ready. This can take a moment."**
  - `x("session.engine_not_responding_title")` = **"OpenCode is not responding"**
  - `x("session.engine_catching_up_title")` = **"OpenCode is catching up"**
  - `x("session.engine_unavailable_title")` = **"OpenCode unavailable"** with action `x("session.engine_reload_action")` = **"Reload engine"**
  - `x("session.assistant_empty_response")` = **"The agent responded with nothing. Try again."**
  - `x("session.title_generation_failed_title")` = **"Automatic task title did not complete"**
- **Primary action**: the composer send button (see §4).
- **Status line** (`x("session.assistant_*")`): **"Idle"**, **"Thinking"**, **"Responding"**, **"Waiting"**, **"Compacting"**, **"Error"**.
- **Session menu items**: **"Pin session" / "Unpin session"**, **"Open as side chat"**, **"Close side chat"**, **"Revert"**, **"Restore"**, **"Delete session"** (`x("session.delete_session_title")` = **"Delete session?"**), **"Rename session"** (`x("session.rename_title")` = **"Rename session"**), **"Edit message"**, **"Copy"**, **"Branch in new chat"**.

### 3.2 `/activity` — Activity

- **Page title**: `x("activity.title")` = **"Activity"**.
- **Region**: `section[data-activity-page]` `aria-label="Activity"` `class="h-full min-h-0 overflow-y-auto"`; inner `mx-auto flex w-full max-w-198 flex-col gap-5 px-4 pb-12 pt-12 lg:pt-…`.
- Groups by time bucket, each `section` with `h2 class="px-3 pb-1.5 pt-4 text-xs font-medium text-muted-foreground"` = **"Today"**, **"Yesterday"**, **"Earlier this week"**, **"Earlier"**.
- **Filters**: `x("activity.filter")` = **"Filter activity"** with **"All"**, **"Skills"**, **"Plugins"**, **"Connections"**.
- **Empty states**: `x("activity.empty")` = **"Nothing new"**, `x("activity.empty_description")` = **"When something is shared with you or changes, it shows here."**, `x("activity.nothing_shared")` = **"Nothing shared with you yet"**, `x("activity.caught_up")` = **"You're caught up"**, `x("activity.no_matches_skill")` = **"No skill changes in the last 30 days"** (and plugin/connection variants).
- **Secondary action**: `x("activity.view_all")` = **"View all"**, `x("activity.show_all")` = **"Show all activity"**, `x("activity.browse_library")` = **"Browse Library"**, `x("activity.open_library")` = **"Open Library"**, `x("activity.ask_admin")` = **"Ask an admin"**.
- Row kinds: `x("activity.kind_provider")` = "Model provider", `kind_skill` = "Skill", `kind_plugin` = "Plugin", `kind_connection` = "Connection".

### 3.3 `/dashboard` — Dashboard (workspace tiles)

- **Page title**: literal **"Dashboard"**.
- **Region**: `div[data-dashboard-page]` `class="mx-auto w-full max-w-5xl px-6 py-8 sm:px-8"`; masonry grid `data-dashboard-masonry`, tiles `data-dashboard-tile` / `data-dashboard-entry`.
- **Signed-out state**: `data-dashboard-signed-out` with a banner `data-testid="dashboard-sign-in-banner"` and `x("dashboard.sign_in_banner")` = **"Sign in to pin the artifacts you and your team check every day."**, plus `data-dashboard-empty` section.
- **Primary action**: create app / new workspace (`x("dashboard.create_workspace_title")` = **"Create Workspace"**, `x("dashboard.create_workspace_confirm")` = **"Create Workspace"**, `x("dashboard.choose_folder")` = **"Choose a folder"**, `x("dashboard.choose_folder_continue")` = **"Choose a folder to continue."**).
- Empty/error texts: `x("dashboard.error_load_orgs")`, `x("dashboard.error_choose_org")`, `x("dashboard.error_connect_worker")`, `x("dashboard.error_workspace_not_ready")`, `x("dashboard.create_local_workspace_title")` = **"Local workspace"**, `x("dashboard.create_sandbox_confirm")` = **"Create as sandbox"**, `x("dashboard.sandbox_get_ready_title")` = **"Sandboxes need Docker"**, `x("dashboard.import_config")` = **"Import config"**.
- **Sections on the dashboard**: `x("dashboard.commands")` = **"Commands"**, `x("dashboard.skills")` = **"Skills"**.

### 3.4 `/apps` and `/apps/:appId` — Apps gallery / app preview

- Same dashboard shell (`data-dashboard-page`, `max-w-5xl`), but the body is the apps gallery component `Thn` → `Ihn`, with a header `data-app-header` and app cards (`data-app-builder-step`, `data-app-creation-stage`, `data-built-app-preview`, `data-built-app-result`).
- **Primary action**: create app (`onCreateApp`), and `x("dashboard.back_to_app")` = **"Back to app"**, `x("dashboard.close_settings")` = **"Close settings"**.
- Empty: `x("dashboard.create_local_workspace_subtitle")` = **"Create a workspace on this device."**

### 3.5 `/automations` — Automations

- **Page title**: literal **"Automations"**.
- Component `Npn` (Den-backed). Regions: an automation list (`data-automation-id`, `data-automation-placement`, `data-automation-model`, `data-automation-runs-on`), a create-automation button (`data-create-automation`), an editor drawer (`data-automation-editor`), run receipts (`data-automation-run-id`, `data-automation-run-in-cloud`), attention badges (`data-automation-needs-attention`, `data-automation-can-use`), runner state (`data-automation-runner-offline`).
- **Signed-out banner**: `x("automations.sign_in_banner")` = **"Sign in to schedule tasks that run on this desktop or in the cloud."**
- **Primary action**: create an automation.
- Error state: heading literal **"Automations could not be loaded"** with a **"Retry"** button.
- Placement options include "desktop" and "cloud-computer" (helper `JWe`).

### 3.6 `/calendar` — Calendar

- **Page title**: literal **"Calendar"**.
- `div[data-calendar-page]` `class="flex h-full min-h-0 flex-col"`.
- **Toolbar** `data-calendar-toolbar`: `flex flex-wrap items-center gap-x-3 gap-y-2 border-b border-border px-4 py-2.5` with view switch (`week` / `day` / `month`, via `?view=`), date nav, range label `data-calendar-range-label`, provider status `data-calendar-provider-status`.
- **Grid** `data-calendar-grid`: a CSS grid with `gridTemplateColumns` per day; day headers `data-calendar-day` with weekday + day number; an "All day" band `data-calendar-all-day`; a scroll region `data-calendar-scroll` with hour rows `data-calendar-hour` (24 rows, `24*Qu` px tall) and half-hour creation slots `data-calendar-slot` (48 per day).
- Blocks: `data-calendar-automation`, `data-calendar-meeting`, `data-calendar-create`, `data-calendar-now`, `data-calendar-locked`, `data-calendar-blocked`, `data-calendar-mock`, `data-calendar-detail`.
- Empty / error: `data-calendar-empty`, `data-calendar-no-organization`, `data-calendar-provider-stale`, `data-calendar-recovery`, `data-calendar-runs-incomplete`.

### 3.7 `/extensions/*` — Library

- **Page title**: `x("settings.tab_extensions")` = **"Library"**; subtitle `x("extensions.subtitle")` = **"Skills, connections, and tools your agent can use."**
- **Surface**: `div[data-extensions-main-surface]` `class="flex h-full min-h-0 w-full flex-col overflow-hidden bg-…"`.
- **Sections (left nav / routes)** — `extensionsSection` values: `all`, `apps`, `connections`, `mcps`, `skills`, `commands`, `agents`, `plugins`, `needs-sign-in`, `needs-admin-setup`, `ready`.
- **Filters**: `x("extensions.filters_label")` = **"Library filters"**; `x("extensions.filter_all")` = "All", `filter_apps` = **"Artifacts"**, `filter_connections` = "Connectors", `filter_mcps` = "MCPs", `filter_plugins` = "Plugins", `filter_skills` = "Skills", `filter_commands` = "Commands", `filter_agents` = "Agents", `filter_needs_sign_in` = "Needs sign-in".
- **Grouped sections** (const `Txn = ["mac","mine","openwork"]`): `x("extensions.section_mac")` = **"On this computer"**, `section_mine` = **"Added by you"**, `section_openwork` = **"From OpenWork"**, `section_openwork_locked` = **"From OpenWork · Sign in to use"**. Header `K1e`: `flex items-center justify-between gap-3 border-b border-dls-border pb-1.5` with `h2 class="flex items-center gap-1.5 text-xs font-medium text-dls-text"`.
- **Table columns** `data-library-columns` (hidden below `lg`): `x("extensions.column_name")`, `column_kind`, `column_from`, `column_description`, plus an action column. Rows: `data-library-row`, `data-library-section`, `data-library-kind`, `data-library-state`, `data-library-locked`, `data-library-ready`, `data-library-action`, `data-library-caption`, `data-library-description`.
- **Empty states**: `x("extensions.empty_all_title")` = **"Your Library is empty"**, `empty_all_hint` = **"Add a skill, a connector or a plugin. New things start just for you."**, `empty_title` = **"Your library is empty."**, `empty_hint` = **"Everything you can use in chat will appear here."**, `empty_filtered_title` = **"No library items match these filters."**, `empty_mcp_title` = **"No MCPs yet"**, `empty_skill_title` = **"No skills yet"**, `empty_plugin_title` = **"No plugins yet"**, `empty_connections` = **"{org} has not shared any connections with you yet. An admin adds them in the OpenWork Cloud dashboard."**
- **Plugin block**: a `<details open>` group titled literal **"OpenCode Plugins"** with a count.
- **Sign-in banner**: `data-testid="library-sign-up-banner"`, `x("extensions.sign_up_banner")`.

### 3.8 `/settings/*` — Settings

Settings nav is grouped (`eFe`):

| group label | tabs in order |
|---|---|
| *Hub* (unlabelled, single item) | **general** — `x("settings.tab_general")` = **"Settings"** |
| `x("settings.group_workspace")` = **"Workspace"** | `preferences`, `permissions`, `extensions`, `advanced` |
| `x("settings.group_global")` = **"Global"** | `ai`, `ollama`, `appearance`, `shortcuts`, `environment` (+ `updates` when auto-update is on, + `debug` when developer mode is on) |
| `x("settings.group_cloud")` = **"Cloud"** | `cloud-account`, `usage` |

Canonical tab id list in the bundle:
`["general","ai","ollama","preferences","permissions","cloud-account","usage","connect","cloud-marketplaces","cloud-providers","skills","extensions","environment","advanced","appearance","shortcuts","updates","recovery","debug"]`

**Tab titles** (`f0`):
| id | label |
|---|---|
| general | **"Settings"** |
| ai | **"AI Providers"** |
| ollama | **"Ollama"** |
| preferences | **"Preferences"** |
| permissions | **"Permissions"** |
| cloud-account | **"Account"** |
| usage | **"Usage"** |
| connect | **"OpenWork Connect"** |
| cloud-marketplaces | **"Collections"** |
| cloud-providers | **"Cloud Providers"** |
| skills | **"Skills"** |
| extensions | **"Library"** |
| environment | **"Environment"** |
| advanced | **"Advanced"** |
| appearance | **"Appearance"** |
| shortcuts | **"Keyboard shortcuts"** |
| updates | **"Updates"** |
| recovery | **"Recovery"** |
| debug | **"Debug"** |

**Tab descriptions** (`Qqe`):
- ai → "Connect OpenAI, Anthropic, local models and more"
- ollama → "Connect to Ollama and manage local models"
- preferences → "Default model, reasoning, and compaction"
- permissions → "Authorized folders and file access"
- usage → "How much of your limits is left"
- shortcuts → "Keys that switch to the models you use most"
- general → `x("settings.tab_description_general")` = "Connect providers, choose the default model, authorize folders, and control the selected OpenWork workspace plus its runtime connection."
- cloud-account → "Sign in, manage your organization, and configure your cloud connection."
- connect → "Use cloud-managed MCP connections shared by your organization."
- cloud-marketplaces → "Browse your organization's collections of plugins and import them into your workspace."
- cloud-providers → "Review organization LLM provider sync status."
- skills → "Browse, edit, and install skills without leaving settings."
- extensions → "Skills, connections, and tools your agent can use."
- environment → "Save API keys and tokens for local agents, skills, and MCP servers. Secrets stay on this device."
- advanced → "Inspect runtime health, connection state, and developer-facing controls."
- appearance → "Adjust how OpenWork looks across desktop, system theme, and app frame."
- updates → "Keep the app current with quiet background checks and install controls."
- recovery → "Fix common issues, reset workspace settings, or clean up leftover data."
- debug → "Review runtime diagnostics, logs, and low-level debugging utilities."

**Route redirects** (legacy → current): `connect → extensions?extensionsSection=all`, `recovery → advanced`, `skills → extensions/skills`, `mcp → extensions/mcps`, `cloud-marketplaces → extensions`, `den|cloud-workers → cloud-account`.

**Key settings surfaces and strings**
- **General**: `x("settings.providers_title")` = "Providers", `providers_desc` = "Connect services for models and tools.", `connect_provider` = "Connect provider", `no_providers_connected` = "No providers connected yet.", `providers_retry` = "Retry"; `x("settings.model_title")` = "Model", `model_section_desc` = "Pick the default chat model and review how it reasons."; `x("settings.capabilities_title")` = "OpenWork server capabilities"; `x("settings.opencode_section_label")` = "OpenCode"; `x("settings.opencode_engine_label")` = "OpenCode engine"; `opencode_engine_desc` = "Local runtime for agents, tools, and model providers."; `opencode_sdk_title` = "OpenCode SDK link"; `x("settings.openwork_server_label")` = "OpenWork server"; `x("settings.openwork_config_sidecar_desc")` = "Local OpenWork server (Bun) that hosts approvals, audit, and OpenCode lifecycle."
- **AI Providers**: `x("settings.api_keys_info")` = "API keys are stored locally by OpenCode. Environment-backed providers must be changed in the worker environment and then reloaded.", `provider_source_api` = "Your key", `provider_source_config` = "Config", `provider_source_custom` = "Custom", `provider_source_env` = "Environment", `provider_source_organization` = "Organization".
- **Appearance**: `x("settings.appearance_title")` = "Appearance", `appearance_hint` = "Match the system or force light/dark mode."
- **Preferences**: `x("settings.model_behavior")` = "Model behavior", `model_behavior_desc` = "Open the default model picker to choose reasoning profiles when they are available.", `auto_compact` = "Auto context compaction", `auto_compact_desc` = "Controls OpenCode compaction.auto for this workspace. Reload the engine after changing it."
- **Permissions**: `x("context_panel.authorized_folders")` = "Authorized folders", `authorized_folders_desc` = "Grant this workspace access to read and edit files in directories outside of its root.", `x("context_panel.effective_permissions")` = "How agents run here", `effective_permissions_desc` = "What the engine will do in this workspace before asking you, and which config decided it. Read from the engine itself."
- **Environment**: `x("settings.environment…")` — API keys and tokens; "Secrets stay on this device."
- **Updates**: `x("settings.auto_update_title")` = "Download automatically", `auto_update_desc`, `background_checks_title` = "Check automatically"; `x("updates.current_version")` = "Current version", `latest_version` = "Latest version", `updates.available` = "Update available", `updates.ready_newest` = "Ready to install: v{version} — newest".
- **Advanced**: `x("settings.engine_title")` = "Engine", `engine_desc` = "Choose how OpenCode runs locally.", `engine_bundled` = "Bundled (recommended)", `engine_system_path` = "System install (PATH)", `engine_custom_binary` = "Custom binary", `engine_bundled_hint` = "Bundled engine is the most reliable option. Use System"; `custom_binary_label` = "Custom OpenCode binary"; `x("settings.nuke_dialog_title")` = "Nuke local state and start fresh?", `nuke_confirmation_label` = "Type NUKE to confirm"; `x("settings.reset_app_data_title")` = "Reset app data"; `x("settings.developer_mode_title")` = "Developer mode"; `x("settings.runtime_config_ownership_title")` = "Runtime config ownership", `runtime_config_legacy_cleanup_title` = "Legacy cleanup".
- **Debug**: `x("settings.debug_opencode_version")` = "OpenCode: {version}", `debug_openwork_server_version` = "OpenWork server: {version}", `debug_desktop_app` = "Desktop app: {version}", `x("settings.agent_diagnostics_title")` = "Agent context diagnostics".
- **Audit log**: `x("settings.audit_log_title")` = "Audit log", `no_audit_entries` = "No audit entries yet."
- **Cloud / Account**: `x("den.signin_title")` = "Sign in to OpenWork Cloud", `x("settings.organization_server_title")` = "Organization server".

---

## 4. THE COMPOSER AND THE TRANSCRIPT

### 4.1 Composer card structure

Root element `Sa{id:"SessionComposer"}`:
```html
<div class="{flush ? "relative z-20" : "sticky bottom-0 shrink-0 z-20 bg-gradient-to-t from-dls-surface via-dls-surface/95 to-transparent px-4 pb-[max(0.5rem,env(safe-area-inset-bottom))] max-lg:px-3 lg:px-8 pt-1"}"
     style="contain: layout style">
  <div class="max-w-[800px] mx-auto">
    <div class="@container/composer relative overflow-visible rounded-[18px] border border-dls-border bg-dls-surface transition-all">
      <!-- 1. topAccessory (optional) -->
      <!-- 2. slash-command popup (absolute above the card) -->
      <!-- 3. drag-and-drop overlay -->
      <!-- 4. body -->
      <!-- 5. toolbar -->
    </div>
  </div>
</div>
```
- The card is a **floating rounded card**: `rounded-[18px]`, 1 px `border-dls-border`, `bg-dls-surface`. **No box-shadow on the card itself**; it sits on a gradient scrim (`from-dls-surface via-dls-surface/95 to-transparent`).
- When a popup or queued-message strip is open the top corners are squared: `Xt = W||E ? "rounded-t-[18px] border-t-transparent" : ""`.
- The popup strip above the card: `absolute bottom-full left-[-1px] right-[-1px] z-30` → `overflow-hidden rounded-t-[20px] border border-dls-border border-b-0 bg-dls-surface shadow-[var(--dls-shell-shadow)]`.

**Rows, top to bottom**

1. **Top accessory slot** — `t.topAccessory`, `relative z-10` (used for queued messages / restored drafts).
2. **Body** — `div.px-4.pt-3.pb-2` containing a Lexical contenteditable (`xGt`).
   - Placeholder: `x("composer.placeholder")` = **"Describe your task..."**
   - Pasted-text and attachment chips are inline in the editor.
3. **Stop hint** (only while busy) — `data-composer-stop-confirmation` `role="status"` `class="mt-2 text-[12px] font-medium text-gray-10"`, text `x("composer.escape_to_stop")` = **"Hit Escape again to stop the agent"**.
4. **Toolbar** — `data-composer-toolbar`
   `class="mt-2 grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-1.5 gap-y-2 max-lg:flex @min-[560px]/composer:flex"`
   - **Row 1 — settings row**: `data-composer-settings`
     `class="col-span-2 row-start-1 flex min-w-0 flex-wrap items-center gap-1 border-b border-dls-border pb-2 max-lg:flex-1 max-lg:flex-nowrap max-lg:border-0 max-lg:pb-0 @min-[560px]/composer:flex-1 @min-[560px]/composer:border-0 @min-[560px]/composer:pb-0"`
     - **Agent picker** (hidden on small screens): `button` `class="flex h-9 max-h-9 max-w-full items-center gap-1 rounded-md px-1.5 text-[12px] font-medium text-gray-10 transition-colors hover:bg-gray-3 hover:text-gray-12"`, `title = x("composer.agent_label")` = **"Agent"**, label `span.max-w-[140px].truncate` = current agent name. Popover: `absolute left-0 bottom-full z-40 mb-2 w-64 overflow-hidden rounded-[18px] border border-dls-border bg-dls-surface shadow-[var(--dls-shell-shadow)]`, header `border-b border-dls-border px-3 pb-1 pt-2 text-[10px] font-semibold uppercase tracking-[0.2em] text-gray-10` = **"AGENT"**, first row `x("composer.default_agent")` = **"Default agent"**.
     - **Model picker** (`NFt`): trigger `button` `aria-label="Change model"` `class="inline-flex h-9 min-w-0 items-center gap-1.5 px-2.5 text-sm text-muted-foreground hover:text-foreground focus-visible:rounded focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50"`. The label span is `max-w-56 truncate` and contains:
       - the model title (`Wg(option)` → `option.title` or `option.modelID`; **"Auto"** for the OpenWork gateway auto model; **"Select model"** when empty),
       - then `" · {effortLabel}"` (the behaviour/effort label; `x` from `Yht`/`H4`),
       - then an optional `" · Fast"` span (`data-testid="model-fast-indicator"`, `class="text-xs font-medium"`).
       - a chevron-down icon `ml size-3`.
       **So the label format is `Model · Effort ▾`** — *not* `Provider · Model · Effort`; the provider appears in the dropdown list rows, not in the trigger.
       Dropdown `data-testid="composer-model-picker"` `class="flex max-h-[min(var(--available-height),36rem)] w-90 max-w-[calc(100vw-2rem)] flex-col overflow-hidden rounded-2xl p-0"`. Contains a search input `aria-label="Search all models"` `placeholder="Search models…"`, an **Effort** sub-menu (`data-slot="model-thinking-submenu"`) with a header row **"Effort"** + the model title, a description paragraph, and option rows (`h-11 w-full justify-between`), plus a favourites/recent model list, a search-empty state **"No models match your search."**, and a footer that can include **"Use OpenWork Models"** / **"Set as default"**.
     - Model-unavailable fallback: a small button with `x("models.refresh_organization_models")` / `x("models.retry_organization_models")` or the text `x("models.model_unavailable_short")` = **"Model no longer available"**.
     - `t.contextControl` (optional extra control).
   - **Row 2 — left cell** (col-start-1 row-start-2): `class="col-start-1 row-start-2 flex shrink-0 items-center gap-1.5"` containing a hidden `<input type="file" multiple>` and the **"+" button**.
     - **"+" attachment control**: `data-composer-plus-trigger`, `title`/`aria-label` = `x("composer.plus_label")` = **"Add files, skills, connectors, and more"**, `class="inline-flex h-9 max-h-9 w-9 shrink-0 items-center justify-center rounded-md outline-none transition-colors focus-visible:ring-3 focus-visible:ring-ring/30"`, open state `bg-gray-3 text-gray-12`, closed `text-gray-10 hover:bg-gray-3`; icon `size-16` (plus glyph).
     - Its menu `data-composer-plus-menu` (`side="top" align="start"`) contains: **"Attach a file"** (shortcut `⌘U` / `Ctrl+U`), **"Recent"**, **"Browse"**, **"Skills"**, **"Connectors"**, **"Plugins"**, **"Agents and commands"**, **"Agents"**, **"Commands"**, **"Files"**, and manage links **"Manage skills"**, **"Manage connectors"**, **"Manage plugins"**, **"Manage agents and commands"**. Search placeholder `x("composer.plus_search_placeholder")` = **"Search files, skills, connectors"**; empty state `x("composer.plus_no_matches")` = **"No matches for “{query}”"**; section empty `x("composer.plus_section_empty")` = **"Nothing here yet"**.
   - **Row 2 — right cell** (col-start-2 row-start-2): `data-composer-actions` `class="col-start-2 row-start-2 ml-auto flex shrink-0 items-center gap-1.5"` — the single **stop / send** control:
     ```html
     <button aria-label="{…}" aria-busy="…"
       class="inline-flex h-9 max-h-9 w-9 shrink-0 items-center justify-center rounded-full transition-colors
              {stopping ? "cursor-wait bg-[var(--dls-accent)] text-[var(--dls-accent-fg)]"
              : isRunning ? "bg-[var(--dls-accent)] text-[var(--dls-accent-fg)] hover:bg-[var(--dls-accent-hover)]"
              : "bg-[var(--dls-accent)] text-[var(--dls-accent-fg)] hover:bg-[var(--dls-accent-hover)]"}">
        <!-- spinner | stop square | send arrow -->
        <span class="sr-only">…</span>
     </button>
     ```
     Labels (aria + sr-only + title): `x("composer.stopping")` = **"Stopping…"** (spinner), `x("composer.stop")` = **"Stop"** (filled square glyph `yJ size 12 fill="currentColor"`), `x("composer.run_task")` = **"Run task"** (arrow glyph `SIe size 15`), or a literal **"Preparing connected service tools…"** while `submissionPreparing`.
     The whole button is a 36 px circle in `--dls-accent` with `--dls-accent-fg` text.
   - The workspace run-mode control (`data-testid="workspace-run-mode-trigger"`) may sit beside the "+" button: `inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-md transition-colors hover:bg-gray-3`, icon turns orange (`text-orange-600 dark:text-orange-400`) when the mode is `run-everything`.

5. **Drag-and-drop overlay** (dropping files over the composer):
   `pointer-events-none absolute inset-3 z-20 flex items-center justify-center rounded-[20px] border-2 border-dashed border-dls-accent bg-[color:color-mix(in_oklab,var(--dls-accent)_10%,transparent)]`
   → inner card `rounded-2xl border border-dls-border bg-dls-surface/95 px-5 py-4 text-center backdrop-blur-sm` with
   - `text-sm font-medium text-dls-text` = `x("composer.attach_files")` = **"Attach files"**
   - `mt-1 text-xs text-dls-secondary` = `x("composer.any_file_type_supported")` = **"Any file type is supported."**

6. **Send-mode footer** (defined strings, usage not in the main bundle): `x("composer.steer")` = **"Send"** (`steer_hint` = "Send now — the agent will adjust mid-task"), `x("composer.queue")` = **"Send when agent finishes"** (`queue_hint` = "Send once the agent finishes the current task"), `x("composer.send_options")` = **"More send options"**, `x("composer.queued_send_now")` = **"Send now"**, `x("composer.queued_reorder")` = **"Drag to reorder"**, `x("composer.queued_edit")` = **"Edit queued message"**, `x("composer.queued_count")` = "{count} queued".

### 4.2 "Progress · N/M" indicator (todo progress panel)

Component `Gan`, rendered above the composer:
```html
<div data-todo-progress-panel data-todo-progress-completed="{done}" data-todo-progress-total="{total}"
     class="overflow-hidden border-b border-dls-border bg-transparent">
  <button class="flex w-full items-center justify-between px-4 py-3 text-xs text-gray-9 transition-colors hover:bg-gray-2/50">
    <div class="flex items-center gap-2">
      <span class="font-medium text-gray-11">Progress · {done}/{total}</span>
    </div>
    <chevron class="text-gray-8 transition-transform rotate-180" />
  </button>
  <!-- expanded -->
  <div class="max-h-60 space-y-2.5 overflow-auto border-t border-dls-border px-4 pb-3">
     <div class="flex items-start gap-2.5 pt-2.5 first:pt-2.5"> …status icon… <label/> </div>
  </div>
</div>
```
- Collapsed label = `` `${x("session.todo_progress_label")} · ${done}/${total}` `` → **"Progress · 2/5"** (literal `session.todo_progress_label` = **"Progress"**).
- Expanded label = just **"Progress"**.
- Also `x("session.todo_progress")` = **"{completed} out of {total} tasks completed"**, `x("session.todo_label")` = **"Tasks"**.

### 4.3 Transcript structure

Message column: `mx-auto flex w-full max-w-3xl flex-col items-start gap-2 px-2 md:px-10` (assistant) / `items-end` (user). Inner wrapper per message: `group flex w-full flex-col gap-0 space-y-2`.

**User message** (`data-message-role="user"`, `data-message-id="{id}"`):
```html
<div class="group flex w-full flex-col items-end gap-1 !select-text">
  <div class="bg-muted text-foreground max-w-[85%] rounded-3xl px-4 py-2.5 leading-6 sm:max-w-[75%] !select-text not-prose">
    <span class="whitespace-pre-wrap">{text}</span>
    <!-- attachment names: <div class="text-xs text-muted-foreground">{name}</div> -->
  </div>
  <!-- hover action row: copy / branch / edit -->
</div>
```
- Right-aligned bubble, `rounded-3xl`, `bg-muted`, max 85 % width (75 % on `sm`+), `px-4 py-2.5 leading-6`.
- Hover actions: **"Copy"**, **"Branch in new chat"** (or **"Branching..."**), **"Edit message"**.

**Assistant message** (`data-message-role="assistant"`):
```html
<div class="group flex w-full flex-col gap-0 space-y-2">
  <!-- per part -->
  text      → <div class="text-foreground prose w-full min-w-0 flex-1 rounded-lg bg-transparent p-0" markdown />
  reasoning → <F8 />
  file      → <div class="w-fit max-w-full">…</div>
  tool-aggregate → <div class="w-full">…</div>
  tool      → <div class="w-full">…</div>
</div>
```
- Assistant text is **not** in a bubble — it is plain markdown on the surface, `prose`, left-aligned.
- **Reasoning / "Thought"** (`F8`, `data-reasoning-block`):
  ```html
  <div class="group flex cursor-pointer items-center gap-1 text-sm text-muted-foreground transition-colors hover:text-foreground">
    <span class="{streaming && 'animate-pulse'}">Thinking… | Thought</span>
    <chevron class="size-3.5 text-muted-foreground/70 transition-transform duration-150 group-data-panel-open:rotate-180" />
  </div>
  <!-- expanded -->
  <div class="h-(--collapsible-panel-height) overflow-hidden transition-[height] duration-150 ease-out …">
    <div class="text-muted-foreground prose mt-1 w-full min-w-0 rounded-lg bg-transparent p-0 text-sm">{reasoning}</div>
  </div>
  ```
  Labels: **"Thinking…"** while streaming, **"Thought"** when finished.

**Tool steps** (`q8`, rendered inside the aggregate):
```html
<div data-capability-call="{toolName}" class="group/step min-w-0">
  <div class="flex min-h-6 min-w-0 items-center gap-2 text-sm text-muted-foreground">
    [connector icon]  [spinner dot]
    <span class="min-w-0 truncate {running && 'ow-text-shimmer motion-reduce:animate-none'}">{LABEL}</span>
    <span class="shrink-0 text-xs text-muted-foreground">{n} times</span>
    <span class="shrink-0 text-xs tabular-nums text-muted-foreground/70">{duration}</span>
    <button data-testid="tool-details-toggle" aria-label="Show technical details for {LABEL}" class="… opacity-0 group-hover/step:opacity-100 …">…</button>
  </div>
  <!-- expanded -->
  {open && <VC part={part} />}
</div>
```
- Indentation: tool steps live inside a container `mt-2 flex flex-col gap-1 border-s border-border ps-3` — a 1 px **inline-start border** plus 12 px padding, i.e. a vertical rail.
- Group header (aggregate `e$e`, `data-tool-aggregate`): a row `flex min-w-0 items-center gap-2 text-sm text-muted-foreground` with the summary label, a count of steps (`"{n} steps"` / `"{n} step"`), `Waiting on {x}`, `"{n} failed"`, and the technical-details toggle.
- **Exact label vocabulary** (verb maps in the bundle):
  - past tense: `ask→Asked, search→Searched, find→Found, get→Fetched, fetch→Fetched, list→Listed, read→Read, check→Checked, create→Created, add→Added, send→Sent, update→Updated, delete→Deleted, remove→Removed, execute→Ran, run→Ran, open→Opened, query→Queried`
  - present tense: `ask→Asking, search→Searching, find→Finding, get→Fetching, fetch→Fetching, list→Listing, read→Reading, check→Checking, create→Creating, add→Adding, send→Sending, update→Updating, delete→Deleting, remove→Removing, execute→Running, run→Running, open→Opening, query→Querying`
  - unknown verbs → **"Used {verb}"** / **"Using {verb}"**
  - **file tools** (`h8`): edit → **"Editing" / "Edited"**, write → **"Writing" / "Wrote"**, read → **"Reading" / "Read"**; the path is rendered by `Kxe` next to the verb, so a step reads **"Read"** + path chip, **"Wrote"** + path chip, **"Edited"** + path chip.
  - **commands**: **"ran command"** (singular) / **"ran {n} commands"**; the command text itself is `Mbe` (truncated to 96 chars + "…").
  - **searches**: **"Searched code" / "Searching code"**, **"Searched files" / "Searching files"**, with the pattern as a separate field.
  - **aggregate summary** (`oKt`): e.g. **"Edited 2 files"**, **"Ran command"**, **"Read 3 files"**, **"Ran 2 searches"** (first letter capitalised).
  - **capability calls**: `Checked {connection} connection`, `Using your {skill} skill`, `Used {action} · {service}` (the ` · ` separator appears here), `Ran a script on OpenWork Cloud`, `Searching your connections for capabilities`, `Searched your connections for “{query}”`.
- **Streaming state**: while a tool is running the label gets `ow-text-shimmer` (a gradient text sweep defined in CSS) and a `size-1 rounded-full bg-muted-foreground` dot or a spinning `Ys size-3.5`.
- **Error state**: the label becomes `"{past} failed"` with a red message line `mt-1 text-xs text-dls-secondary role="alert"`.
- **Repeat**: `"× {n}"` (`data-tool-aggregate-repeat`) for repeated identical reads.

**Other transcript blocks**
- Loading message: `data-loading-message="starting|working"`, `class="py-1 text-sm text-muted-foreground"`, text **"Starting…"** or **"Working {Xs}"**.
- Reconnecting message: `data-loading-message="reconnecting"` → **"Connection lost — reconnecting…"**.
- Permission request card: `x("session.permission_title_bash")` = "Run a shell command?", `permission_title_edit` = "Modify files?", `permission_title_read` = "Read files?", `permission_title_task` = "Start a subtask?", `permission_title_external_directory` = "Access an external folder?", `permission_message` = "OpenCode is requesting permission to continue.", `permission_decision_hint` = "Allow once for this request, or allow for session when you trust this scope.", `allow_once` = "Allow once", `allow_for_session` = "Allow for session", `deny` = "Deny".
- Question modal: `x("question_modal.question_counter")` = "Question {current} of {total}", `custom_answer_label` = "Or type a custom answer".
- Sub-agent run: `data-subagent-run`, `data-subagent-session-id`, `data-subagent-activity`.

---

## 5. OPENCODE V1 → V2 UPGRADE SURFACES (must be excluded from a re-implementation)

All of these live in the `engine_migration.*` i18n namespace (49 keys) plus one settings section, one command-palette group, one toast, and one banner. **Every one of them is OpenWork/OpenCode-engine specific and should be deliberately excluded from a different product.**

### 5.1 Upgrade notice toast (floating, bottom of window)

- Component `AMt`, rendered by `IMt` when the org has `engineV2Upgrade === true`, the engine is `v1`, `v1HistoryAvailable === true`, no migration is running, and the user has not snoozed it.
- `data-testid="engine-upgrade-notice"`, `role="status"`.
- Class: `pointer-events-auto flex max-w-xl items-center gap-3 rounded-2xl bg-popover px-4 py-3 text-popover-foreground shadow-[var(--dls-card-shadow)] ring-1 ring-foreground/5`.
- Contents: OpenWork mark image (`/openwork-mark.svg`, `size-4 shrink-0 opacity-80 dark:invert`), text `x("engine_migration.upgrade_notice")` = **"A chat upgrade is available in OpenWork."**, and two buttons:
  - `x("engine_migration.upgrade_later")` = **"Later"** (ghost, size xs)
  - `x("engine_migration.upgrade")` = **"Upgrade"** (size xs)
- Snooze: localStorage key `openwork.engineUpgrade.snoozedUntil`, snooze window `4320*6e4` ms (≈ 72 h).

### 5.2 Upgrade / migrate consent dialog

- Component `gMt`, `data-testid="engine-migration-consent"`, `data-mode="{upgrade|migrate}"`.
- Title: `x("engine_migration.upgrade_consent_title")` = **"Upgrade chats?"** (upgrade mode) or `x("engine_migration.consent_title")` = **"Migrate chats to OpenCode v2?"** (migrate mode).
- Body: `x("engine_migration.upgrade_consent_body")` = **"Copies your chats to OpenCode v2 on this computer, backing up its existing chats first, then switches OpenWork to v2. Your v1 chats stay as they are. OpenWork may be slow until it finishes."** / `x("engine_migration.consent_body")` = **"Copies your OpenCode v1 chats into v2 on this computer. Your v1 chats stay as they are, and chats already in v2 are skipped. OpenWork may be slow until it finishes."**
- Warning banner when tasks are running: `x("engine_migration.running_tasks_one")` = **"1 task is still running"** / `running_tasks_other` = *"{count} tasks are still running"**, body `x("engine_migration.running_tasks_migrate")` = **"Chats copied mid-task can end up incomplete in v2. Wait for them to finish, or migrate anyway."**
- Error: destructive alert with `x("engine_migration.error_note")` = **"Migration didn't finish"**… actually the error title is `x("engine_migration.error_title")` = **"Migration didn't finish"** and note `x("engine_migration.error_note")` = **"Chats already copied are kept, and trying again skips them. Your v1 chats aren't changed."**
- **"What changes in migrated chats"** — a `<details>` block (`group text-xs text-muted-foreground`, summary with a rotating chevron):
  - `x("engine_migration.what_changes")` = **"What changes in migrated chats"**
  - `<ul class="mt-2 grid list-disc gap-1 ps-8">`:
    - `x("engine_migration.change_permissions")` = **"Chat permissions and undo history reset. Review permissions before continuing a migrated chat."**
    - `x("engine_migration.change_attachments")` = **"Unsupported history or attachments may be left out."**
    - `x("engine_migration.change_sync")` = **"Later v1 changes don't sync to chats already copied."**
    - `x("engine_migration.change_plugins")` = **"v1 plugins need v2-compatible replacements."**
    - `x("engine_migration.change_engine")` = **"Your chat engine doesn't change until you switch."**
- Buttons: **Cancel** (`x("common.cancel")`), and either **"Migrate chats"** (`x("engine_migration.migrate")`) / **"Upgrade"** (`x("engine_migration.upgrade")`), or **"Migrate anyway"** (`x("engine_migration.migrate_anyway")`) when tasks are running.

### 5.3 Migration progress dialog

- Component `_Mt`, `data-testid="engine-migration-progress"`, `data-state-kind="{running|completed|error}"`.
- Title: `x("engine_migration.progress_title")` = **"Migrating chats to OpenCode v2"** / `x("engine_migration.done_title")` = **"Chats migrated to OpenCode v2"** / `x("engine_migration.error_title")` = **"Migration didn't finish"**.
- Body: `x("engine_migration.progress_note")` = **"OpenWork may be slow or unstable until this finishes. Your v1 chats aren't changed."**
- Progress bar (`mMt`): a `Progress` bar + `x("engine_migration.progress_copied")` = **"{done} of {total} chats copied"** (`data-testid="engine-migration-count"`), and `x("engine_migration.progress_total_one")` = **"1 chat to copy"** / `progress_total_other` = **"{total} chats to copy"**.
- Buttons by state:
  - running → **"Continue using OpenWork"** (`x("engine_migration.continue_in_background")`)
  - completed, staying on v1 → **"Not now"** (`x("engine_migration.not_now")`) + **"Switch to OpenCode v2"** (`x("engine_migration.switch_to_v2")`)
  - completed, switched → **"Done"** (`x("engine_migration.done")`)
  - error → **"Close"** (`x("common.close")`) + **"Try again"** (`x("engine_migration.try_again")`) or **"Migrate anyway"** when tasks are running.

### 5.4 Migration banner (in-window strip)

- Component `vMt`, rendered when the migration runs with `view === "banner"`; anchored to the bottom of the chrome via the CSS variable `--engine-migration-chrome-bottom`, measured from `[data-session-header], [data-settings-titlebar], [data-sidebar-titlebar], .window-titlebar` with a `ResizeObserver` + `MutationObserver`.
- Contents: spinner `size-4 shrink-0 animate-spin text-muted-foreground motion-reduce:animate-none`, title `x("engine_migration.banner_title")` = **"Migrating chats to OpenCode v2"**, note `x("engine_migration.banner_note")` = **"OpenWork may be unstable until this finishes."**, and a button `x("engine_migration.show_progress")` = **"Show progress"**.
- Class: `… rounded-2xl bg-popover px-4 py-3 … shadow-[var(--dls-card-shadow)] ring-1 ring-foreground/5`.

### 5.5 Engine-switch prompt dialog (v1 ⇄ v2)

- Component `bMt`, `data-testid="engine-switch-prompt"`.
- Title: `x("engine_migration.switch_running_title_one")` = **"1 task is still running on OpenCode {engine}"** / `switch_running_title_other` = **"{count} tasks are still running on OpenCode {engine}"**.
- Body: `x("engine_migration.switch_from_v1")` = **"They keep running on v1, but OpenWork won't show them until you switch back."** (switching v2→v1) or `x("engine_migration.switch_from_v2")` = **"Switching to v1 stops OpenCode v2 and interrupts them."**
- Buttons: `x("engine_migration.keep_engine")` = **"Keep OpenCode {engine}"** and `x("engine_migration.stop_and_switch")` = **"Stop tasks and switch"** (v2→v1, destructive) or `x("engine_migration.switch_anyway")` = **"Switch anyway"**.

### 5.6 Settings → Advanced → "OpenCode engine" section (the version selector)

- Settings section id `advanced-experimental-engine`, header `pf` = **"OpenCode engine"**.
- **Version selector row**: label `x("settings.…")` → literal **"Chat engine"**; a `ToggleGroup` with `aria-label="Chat engine"` and two items:
  - `data-engine="v1"` → **"OpenCode v1"**
  - `data-engine="v2"` → **"OpenCode v2 (preview)"**
- Status lines: literal **"OpenCode v2 is starting…"**; error paragraph `text-xs text-destructive`.
- **Migration row**: label literal **"V1 chat history"**; button either
  - **"Migrate chats to OpenCode v2"** (disabled unless a migration is available), or
  - `x("engine_migration.show_progress")` = **"Show progress"** while migrating.
- `<details>` **"Engine details"** → **"Each engine has its own chat history. Switching engines does not migrate chats."** and **"OpenCode {version} · {n} providers · {n} models"**.
- The row also reports `x("engine_migration.settings_starting")` = **"Migrating chats."** and `x("engine_migration.settings_running")` = **"Migrating chats: {done} of {total}"**.

### 5.7 Command-palette entries

Group **"actions"**, surfaced by the root palette (`placeholder` "Search actions and settings…", title `x("session.palette_title_actions")` = **"Quick actions"**):
- id `opencode.switch-v1`, title **"Switch to OpenCode v1"**, keywords `["engine","toggle","enable","opencode","v1"]`, meta "Selected" / "Preview".
- id `opencode.switch-v2`, title **"Switch to OpenCode v2"**, keywords `["engine","toggle","enable","opencode","v2"]`, meta "Preview".
- id `opencode.migrate-v2`, title **"Migrate chats to OpenCode v2"**, keywords `["migration","history","import","v1","v2"]`.
- Their `detail` strings: **"Reconnect to check the chat engine."**, **"Checking chat engine…"**, **"Available in the desktop app with a local server connection."**, **"Wait for chat migration to finish."**, **"Update OpenWork to migrate chats."**.

### 5.8 Toasts

- Success: `x("engine_migration.upgraded_title")` = **"Upgraded to OpenCode v2"**, with description `x("engine_migration.migrated_summary_one")` = **"Migrated 1 chat; {skipped} already in v2."** / `migrated_summary_other` = **"Migrated {imported} chats; {skipped} already in v2."**
- `x("engine_migration.done_title")` = **"Chats migrated to OpenCode v2"** (banner + toast).
- Failure: `x("engine_migration.start_failed")` = **"Couldn't start the migration. Try again."**, `x("engine_migration.switch_failed")` = **"Couldn't switch engines. Try again."**

### 5.9 Other engine-version strings that are part of the same surface (lower risk, still engine-specific)

- `x("settings.engine_title")` = "Engine", `engine_desc` = "Choose how OpenCode runs locally.", `engine_bundled` = "Bundled (recommended)", `engine_system_path` = "System install (PATH)", `engine_custom_binary` = "Custom binary", `engine_bundled_hint` = "Bundled engine is the most reliable option. Use System".
- `x("settings.custom_binary_label")` = "Custom OpenCode binary", `custom_binary_hint` = "Use this to point OpenWork at a local OpenCode build".
- `x("settings.opencode_engine_label")` = "OpenCode engine", `opencode_engine_sidecar` = "OpenCode engine", `opencode_engine_desc` = "Local runtime for agents, tools, and model providers.", `opencode_sdk_title` = "OpenCode SDK link", `opencode_sdk_desc` = "Browser → engine connection." (shipped as mojibake `Browser â†' engine connection.`), `opencode_section_label` = "OpenCode".
- `x("settings.openwork_config_sidecar_desc")` = "Local OpenWork server (Bun) that hosts approvals, audit, and OpenCode lifecycle."
- `x("settings.auto_compact_desc")` = "Controls OpenCode compaction.auto for this workspace. Reload the engine after changing it."
- `x("settings.config_updated")` = "Configuration updated. Reload the engine if the change affects OpenCode."
- `x("system.reload_body_*")` strings (7 variants) all mention OpenCode/`opencode.json`/npm plugins.
- `x("session.permission_message")` = "OpenCode is requesting permission to continue." and the four `permission_message_*` variants.
- `x("session.doom_loop_message")` = "OpenCode detected repeated tool calls with identical input…".

**Not determinable from the bundle:** whether a given locale ships every `engine_migration.*` key (the Chinese locale dictionary found at ~byte 820 000 contains a subset: `progress_note`, `upgrade`, `upgrade_later`, `upgrade_notice`, `upgrade_consent_title`, `upgrade_consent_body`, `upgraded_title`).

---

## 6. SIGN-IN AND ONBOARDING SCREENS

### 6.1 `/signin` — `BAt` (component `zAt` with `variant:"fullscreen"`)

Layout:
```html
<div class="relative min-h-dvh bg-background text-foreground">
  <div class="pointer-events-none absolute inset-0 z-0 overflow-hidden opacity-[0.1] dark:invert">{background artwork}</div>
  {app frame chrome}
  <div class="relative z-10 flex min-h-dvh items-center justify-center px-6 py-16">
    <div class="w-full max-w-[720px] rounded-3xl border border-border bg-background px-8 pb-12 pt-10 sm:px-16 sm:pb-16 sm:pt-14">
      <!-- logo row -->
      <!-- h1 + subtitle -->
      <!-- cloud panel -->
    </div>
  </div>
</div>
```
- **Logo row**: `<img src={brandLogo ?? "/openwork-mark.svg"} width=26 height=26 class="max-h-[26px] shrink-0 object-contain object-left dark:invert"/>` + `<span class="text-[15px] font-semibold tracking-tight text-foreground">{appName}</span>` (appName default "OpenWork", overridable by `brandAppName`).
- **H1**: `<h1 class="text-[30px] font-semibold leading-[38px] tracking-[-0.03em] text-foreground sm:text-[38px] sm:leading-[46px]">Welcome to {appName}</h1>`
- **Subtitle**: `x("welcome.subtitle")` = **"Your computer, but it works for you."** — `text-[15px] leading-[23px] text-muted-foreground`.
- **Cloud panel** (`zAt`, `variant:"panel"`): class `${PAt} space-y-4`:
  - Section title row: cloud icon `size-13 text-dls-secondary` + `x("den.cloud_section_title")` = **"OpenWork Cloud"**, then `x("den.signin_title")` = **"Sign in to OpenWork Cloud"** (`text-sm font-medium text-dls-text`).
  - **Developer mode only**: an "Cloud control plane URL" text input (`x("den.cloud_control_plane_url_label")`, hint `x("den.cloud_control_plane_url_hint")`) + buttons **Reset**, **Save**, **Open** (`x("den.cloud_control_plane_open")`).
  - Base-URL error: `x("den.error_base_url")` = **"Enter a valid http:// or https:// Cloud control plane URL."**
  - Status message (green): `x("den.status_browser_signin")` = **"Finish signing in in your browser to connect OpenWork."**, `den.status_browser_signup` = **"Finish account creation in your browser to connect OpenWork."**, `den.status_cloud_signed_in_as` = **"Connected OpenWork Cloud as {email}."**, `den.status_cloud_signin_done` = **"Connected OpenWork Cloud."**, `den.status_base_url_updated`, `den.status_loaded_orgs_one/other` = **"Connected {count} organization(s)."**, `den.status_loaded_workers_one/other` = **"Loaded {count} worker(s) for {name}."**
  - Hint: `x("den.auto_reconnect_hint")` = **"Finish auth in your browser and OpenWork will reconnect here automatically."**
  - **Buttons** (row `flex flex-wrap items-center gap-2`):
    1. primary — `x("den.signin_button")` = **"Sign in"** (opens browser auth, appends an external-link icon)
    2. outline — `x("den.create_account")` = **"Create account"**
    3. outline — `x("den.paste_signin_code")` = **"Paste sign-in code"** / `x("den.hide_signin_code")` = **"Hide sign-in code"**
  - **Manual sign-in panel** (when the paste panel is open): text input labelled `x("den.signin_link_label")` = **"Sign-in link or one-time code"**, placeholder `x("den.signin_link_placeholder")` = **"openwork://den-auth?... or pasted code"**, hint `x("den.signin_link_hint")` = **"If your browser doesn't bounce back into OpenWork automatically, paste the sign-in link or one-time code from OpenWork Cloud here."**; button `x("den.finish_signin")` = **"Finish sign-in"** (or `x("den.finishing")` = **"Finishing..."** while busy); note `x("den.signin_code_note")` = **"Accepts an openwork://den-auth link or the raw one-time grant."**
  - **Error**: `x("den.error_paste_valid_code")` = **"Paste a valid OpenWork sign-in link or one-time sign-in code."**, `x("den.error_signin_failed")`, `x("den.error_no_token")`.
- Also: the sign-in page listens for an `openwork://den-auth` grant in the URL (`?grant=…`), which is consumed and stripped from the URL.

### 6.2 `/welcome` — `ikn` → `$wn`

Same fullscreen card shell as `/signin` (identical card classes and logo row), but:
- **H1**: `x("welcome.title")` = **"Welcome to OpenWork"** (not "Welcome to {appName}").
- **Subtitle**: `x("welcome.subtitle")` = **"Your computer, but it works for you."**
- **Buttons** (`mt-11 flex flex-col gap-3`):
  1. `x("welcome.sign_in_cloud")` = **"Sign in to OpenWork Cloud"** — `size="lg" class="h-12 w-full text-[15px] font-semibold"`, `data-testid="welcome-team-signin"` (only when a team/org is in play).
  2. `x("welcome.use_without_cloud")` = **"Use Without Cloud"** (or `x("welcome.creating_workspace")` = **"Creating workspace…"** while busy) — `size="lg" variant="outline" class="h-12 w-full text-[15px] font-medium"`, `data-testid="welcome-use-without-cloud"`. Clicking it opens a native folder picker titled `x("onboarding.authorize_folder")` = **"Authorize folder"** and creates a local workspace.
  3. A quiet two-line link button `class="w-full rounded-lg px-3 py-2 text-left text-sm text-muted-foreground transition-colors hover:bg-accent/50 hover:text-foreground"` `data-testid="welcome-join-org"`:
     - `x("welcome.join_org")` = **"Join your organization"** (`font-medium text-foreground/90`)
     - `x("welcome.join_org_subtitle")` = **"Paste your invite link, install link, or server URL"** (`mt-0.5 block text-xs text-muted-foreground`)
     This opens a dialog: title `x("welcome.organization_server_dialog_title")` = **"Connect to your organization's server"**, description `x("welcome.organization_server_dialog_desc")` = **"Paste the server URL your IT team shared. OpenWork will use it before sign-in and cloud features."**, field label `x("welcome.organization_server_url_label")` = **"Organization server URL"**, placeholder `x("welcome.organization_server_url_placeholder")` = **"https://openwork.yourcompany.com"**, error `x("welcome.organization_server_error")` = **"Enter a valid http:// or https:// OpenWork server URL."**, plus a link `x("welcome.organization_server_link")` = **"Using OpenWork on-premises?"**.
  4. Optional manual folder entry (developer path): a dashed card `rounded-xl border border-dashed border-border p-3` with a field labelled **"Daytona folder path"**, placeholder `/workspace/my-project`, and a button **"Use this folder"**.
- Error paragraph: `text-center text-xs text-destructive`.
- Redirects: to `/session` if onboarding was already completed; to `/onboarding` once signed in.

### 6.3 `/onboarding` — `gRt` (org onboarding)

Shell: `Tg` (page frame) → `wm` (window chrome) → `df` (titlebar) → `P_` (scroll container) → `km` (section heading) → `am`/`gR` (content).

- **"Your organization"** — `Sm` heading **"Your organization"** with a body **"Loading organizations..."** while `listOrgs()` is in flight.
- **"Choose your organization"** — heading `Sm` **"Choose your organization"**, body `mo variant="destructive"` = "Unable to load organizations." (or the error message).
- Auto-select path: if the org has exactly one organisation it is selected automatically and the flow continues to the resources step (`_Rt`).
- Choose-org path: `yRt` lists the organisations (`choose-org` state) with a **Continue** action.
- **Resources step** (`_Rt`): lists org LLM providers, gateway providers and marketplaces (from `listOrgLlmProviders`, gateway provider and marketplace endpoints); `autoContinue` variant `fRt` shows the prepared state.
- Components used: `Tg` page frame, `km` heading block, `Sm` heading text, `am` body block, `gR`/`_R` list, `vR` loading state, `mo` destructive alert, `po` alert body, `fl` alert icon.

---

## 7. WHAT IS **NOT** DETERMINABLE FROM THE BUNDLE

- The exact pixel width of the `data-session-header` when no header-actions slot is present (only the `min-h-13` variant and the CSS `--window-titlebar-height: 40px` / `48px` are determinable).
- Whether a fixed vertical icon "right rail" exists — the bundle contains a resizable **workspace right sidebar** (72 px collapsed / 520 px expanded) and a **side panel**, but no dedicated icon-rail component was found in `app-wParlLfH.js`; the rail icons may live in a lazy chunk.
- The full visual spec of the `workspace-file-tree-Bpcl4CE6.js` and `artifact-*` chunks (only their mount points and props were read here).
- Locale coverage per key — the bundle contains at least one non-English dictionary (Chinese, around byte 820 000) that is a subset of the English one.
- The `composer.steer` / `composer.queue` / `composer.send_options` send-mode controls are defined in the dictionary but no call site was found in `app-wParlLfH.js`; they may live in a lazy chunk.
- The exact `Extensions` (Library) sidebar nav rendering — the section ids are determinable (`all`, `apps`, `connections`, `mcps`, `skills`, `commands`, `agents`, `plugins`, `needs-sign-in`, `needs-admin-setup`, `ready`) but the nav component's markup was not located.
