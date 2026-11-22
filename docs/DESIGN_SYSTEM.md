# XELOXY design system

This is the single source of truth for the XELOXY interface's visual language,
required by V2-D-P1. It is implemented in
`crates/xeloxy-ui/src/assets/styles.css`. The stylesheet keeps every class
selector the frontend modules emit, so all behaviour, routes and interactions
are unchanged; only the material, typography, spacing and depth are
redesigned. The Rust backend and the nano-cube avatar renderer are untouched.

## Design identity

XELOXY reads as an intelligent, premium, trustworthy desktop product. The
teal brand (`#5ad1c8`) is the recognizable accent, used with restraint. The
interface is a coherent glass material system over a gently lit ambient
background, not a flat dark surface with bordered boxes. Both themes are
first-class. No remote fonts, images or scripts are used.

## Token architecture

Three layers, following the design-system skill:

1. **Primitive** — raw values: the teal and neutral ramps, spacing (`--s-1`
   to `--s-10`), radius (`--r-xs` to `--r-pill`), type scale (`--fs-2xs` to
   `--fs-3xl`), weights, line heights, the Segoe UI font stack, motion
   durations and blur amounts.
2. **Semantic** — purpose aliases: `--bg-base`, the ambient gradients,
   `--glass-bg` / `--glass-bg-strong` / `--glass-bg-soft`, `--glass-border`,
   `--glass-highlight`, `--tx` / `--tx-2` / `--mu`, `--ac`, `--ln`, the status
   colours, shadows and the focus ring. The light theme overrides this layer
   only.
3. **Component** — the shared classes (`.pb`, `.ol`, `.cd`, `.cb`, `.pop`,
   `.md`, `.in`, `.tg`, `.chip`, `.it`, `.ft`, and so on) consume the semantic
   tokens. There are no raw hex values in the component rules.

## Material system

An ambient layer (`body::before`) paints three soft radial gradients once,
behind everything. A second light field (`.main::before`) sits behind the
workspace content. Elevated surfaces refract this light:

- **Sidebar, header, composer, popovers, modals, toasts** use
  `backdrop-filter: blur(...)` with saturate, a translucent gradient fill, a
  low-opacity border and an inset highlight.
- **Cards, rows, tables, board lists** use a lighter translucent gradient with
  a fine border and a soft shadow, without backdrop blur, so GPU cost stays
  bounded on the Arc A380.
- A `@supports` fallback gives solid surfaces where backdrop filtering is
  unavailable.

Depth is layered: background (0), workspace content (1), header (5), sidebar
(6), popovers (20), overlays (30), toasts (50). Not every surface is equally
elevated.

## Typography

Native Windows stack: `Segoe UI Variable Text`, `Segoe UI`, `system-ui`.
Scale: page heading 20px, section 17px, card title 15px, body 14px, secondary
13px, metadata 12px, compact status 11px. Controlled line heights (1.25 for
headings, 1.5 for body), consistent weights, tabular numerals for counters and
times, single-line titles with ellipsis.

The scale is a set of named steps, not a set of sizes picked per element:

| Token | Size | Used for |
| --- | --- | --- |
| `--fs-2xs` | 11px | uppercase group labels, key caps, board labels |
| `--fs-xs` | 12px | metadata, helper text, chips |
| `--fs-sm` | 13px | labels, buttons, fields, table body |
| `--fs-md` | 14px | body text, card body, inputs |
| `--fs-lg` | 15px | card titles, the header bar |
| `--fs-xl` | 17px | section headings |
| `--fs-2xl` | 20px | page headings |
| `--fs-3xl` | 24px | display numbers |

Leading is a token too: `--lh-tight` 1.25 for headings, `--lh-heading` 1.3 for
titles, `--lh-body` 1.5 for body text, `--lh-meta` 1.45 for metadata. Weights
are `--fw-regular` 400, `--fw-medium` 500, `--fw-semibold` 600 and
`--fw-bold` 700. Nothing on the screen is set above 700: `b` and `strong` are
pinned to `--fw-bold`, because the browser's default `bolder` resolves to 900
and 900 is not a step on this scale.

Uppercase labels are tracked at 0.04em, never more. A label that is tracked
too widely reads as a different word rather than as a label.

## Controls

Every control has default, hover, active, focus, disabled and (where relevant)
loading or feedback states. The primary button is a teal gradient with a soft
accent shadow; secondary buttons are glass outline; destructive actions are
visually distinct without flooding the screen with red. Switches, chips,
inputs, selects and the segmented view selector share the same tokens.

Control sizes are tokens, so a control is the same size wherever it appears:

| Token | Size | Used for |
| --- | --- | --- |
| `--ctl-h-sm` | 28px | chips, icon buttons, compact list actions |
| `--ctl-h-md` | 32px | primary and secondary buttons, fields, switches |
| `--ctl-h-lg` | 40px | the one action on a screen that must stand out |
| `--field-h` | 32px | inputs, selects and text fields |
| `--icon-sm` / `--icon-md` / `--icon-lg` | 14 / 16 / 20px | glyph sizes |
| `--bar-h` | 46px | the header row that names the screen |
| `--card-pad-y` / `--card-pad-x` | 12 / 14px | the padding inside a card |

The classes that carry them:

- `.pb` — primary button, 32px tall, pill, teal gradient. `.pb.sq` is the
  square variant for a primary button that holds one glyph.
- `.ol` — secondary button, 32px tall, glass outline. `.ol.er` is the
  destructive variant. `.ol.ib` is the square outline variant.
- `.ib` — icon button, a 28px square around a 16px glyph.
- `.hb` — a title-bar back button, a glyph and a label together.
- `.chip` — 28px tall, for a filter or a choice.
- `.in` — 32px tall, for inputs, selects and text areas.
- `.tg` — a switch, 38 by 24px, which meets the 24px minimum target size.
- `.cd.pad` — a card, padded 12 by 14px.

A button never wraps its label. A field that sits beside a button shares the
row with it: the field takes the room that is left over and the button keeps
the width its own label needs, so a label never breaks onto a second line and
the button never grows into a tall pill.

The compact preference (`html.compact`) lowers the control heights by 4px and
the header bar by 4px, so the same tokens carry the denser mode.

## Themes

Dark: a deep blue-black base (`#0d1420`) with teal, blue and violet ambient
light, bright text and translucent light surfaces. Light: a soft `#eef2f8`
base with the same ambient treatment, dark text and white glass surfaces. The
system/theme preference is preserved through the existing settings route.

## Motion

Transitions are 120–180ms with an ease curve. Popovers, modals and toasts have
subtle entrance animations. Buttons step on hover and press on click. Cards
lift 2px on hover. `prefers-reduced-motion` removes all animation and the
shimmer. No scroll-linked motion, no continuously repainted blurred regions.

## Responsive

The shell recomposes rather than shrinking: secondary panels become fixed
overlays below 1100px, card grids become single-column below 900px, and
content width is capped on very wide screens. Session and workspace names stay
on one line with ellipsis. The avatar uses its existing round/minimized
presentation at narrow widths.

The app sidebar folds to a 72px icon rail below 700px, not below 800px. A
folded rail that hides the search, the notifications and the workspace names
is worse than a tighter work area, so the fold waits until the window is
narrow enough that a full sidebar would squeeze the work. In the folded rail
the brand row becomes a short column, a workspace is a 32px square carrying
its colour dot, and the workspace menu is on the right click, the same as a
session row. The window's own minimum is 640 by 480, and the layout holds
together there.

The geometry is checked, not assumed. `tools/ui-type/responsive.js` puts the
running app through 1920x1080, 1440x900, 1366x768, 1280x720, 1024x768,
800x600 and 640x480, and through 100%, 125% and 150% display scaling, and
fails if the page scrolls sideways, if a control is smaller than 24px in
either direction, if a word is cut off, or if the walk did not reach the
screen it meant to measure.

## Avatar integration

The nano-cube renderer, portrait, materials and camera engine are unchanged.
Only its surrounding chrome is integrated: a soft glass seam on the panel
edge, glass camera/minimize controls in the bar, and a floating glass footer
with the model name and Speak action. The avatar's colour constants were
recoloured from purple/blue to the teal/aqua brand family so the stage matches
the application identity; status colours (amber, green, red) stay semantic.

## Accessibility

Focus rings are visible on every interactive element. Controls carry labels.
Status is not colour-only (text labels accompany coloured dots). Contrast is
preserved over translucent surfaces. Reduced motion is respected. The type
scale stays readable at 150% scaling.

Every control is at least 24px in both directions, which is the WCAG 2.2
minimum target size, and the everyday controls are 28px or 32px. The
responsive check enforces the floor rather than trusting it.
