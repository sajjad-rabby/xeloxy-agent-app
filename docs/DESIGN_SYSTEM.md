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

## Controls

Every control has default, hover, active, focus, disabled and (where relevant)
loading or feedback states. Buttons are compact (34px minimum height) with a
consistent pill or soft-rectangle shape. The primary button is a teal gradient
with a soft accent shadow; secondary buttons are glass outline; destructive
actions are visually distinct without flooding the screen with red. Switches,
chips, inputs, selects and the segmented view selector share the same tokens.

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

The shell recomposes rather than shrinking: the sidebar collapses to a 56px
rail below 800px, secondary panels become fixed overlays below 1100px, card
grids become single-column below 900px, and content width is capped on very
wide screens. Session and workspace names stay on one line with ellipsis. The
avatar uses its existing round/minimized presentation at narrow widths.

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
