# XELOXY design audit

This is the audit required by V2-D1. It records the current design system,
the inconsistencies found and the controlled changes planned for V2-D2 to
D5. The audit was taken from `crates/xeloxy-ui/src/assets/styles.css` and the
running app at 1440x900. The baseline screenshots are in
`docs/visual/baseline-before/`.

## Current tokens

The stylesheet defines one token block in `:root` and a light-theme override:

- Surfaces: `--bg`, `--sd`, `--cd`, `--hv`, `--ln`
- Text: `--tx`, `--mu`, `--pb`, `--pt`
- Accent and status: `--ac`, `--ok`, `--wn`, `--er`
- Layout: `--sdw` (sidebar width, 248px)

There are no tokens for radius, spacing, shadow, blur, font size or motion.
Those values are written directly into the rules, which is why a consistent
refinement needs new tokens rather than edits to scattered literals.

## Findings

### D-A1: no surface depth system

Cards, the sidebar, popovers, modals and the composer all use the same flat
`--cd` fill and a 1px `--ln` border. There is no layering: a modal does not
read as above the page except for the dark overlay behind it.

Planned change: add `--surface-1` to `--surface-3` tokens with subtle
translucency, a fine highlight border and a soft shadow. Apply them by layer
so a modal sits above a popover, which sits above a card.

### D-A2: no blur or glass treatment

No rule uses `backdrop-filter`. The interface is entirely opaque. The
directive asks for a sophisticated but restrained glass language.

Planned change: add a `--glass-blur` token and apply `backdrop-filter` only
to elevated surfaces (popovers, modals, the composer, the sidebar) behind an
`@supports` guard. Cards keep a very light treatment so the main area stays
readable and cheap to paint.

### D-A3: radius values are inconsistent

The rules use 6px, 7px, 8px, 10px, 12px and 16px radii, plus 999px pills.
Some of that is intentional (pills, the logo), but the card and control
radii have no scale.

Planned change: add `--r-sm`, `--r-md`, `--r-lg` and keep the pill radius as
a named token. Map existing values onto the scale without changing the
geometry of the reference layout more than necessary.

### D-A4: typography has no scale

The body is 14px, `.sm` is 12px, `.grp` is 12px, `.chip` is 13px, `.tb th`
is 12px, `pre` and `.kb` are 12px. Headings are set by the markup with
inline sizes in several views. There is no line-height or weight scale.

Planned change: add `--fs-xs` to `--fs-xl` tokens and a line-height token.
Apply them to the shared classes first, then to the view headings that use
inline sizes. Keep the smallest text at 12px so it stays readable.

### D-A5: control heights vary

Buttons use 7px 14px padding, inputs 9px 12px, toggles 24px, rows 12px
padding. The result is a slightly loose desktop density.

Planned change: add `--control-h` and `--row-pad` tokens and apply them to
`.pb`, `.ol`, `.in`, `.it` and `.sr`. Keep click targets at least 28px high.

### D-A6: interaction states are thin

Only `button:hover`, `button:focus-visible` and `.it.on` are defined. There
are no distinct active or selected states for cards, rows or chips, and no
disabled treatment beyond the browser default.

Planned change: add hover, active, selected and disabled rules for the
shared classes using the new tokens. Keep focus visible with the accent.

### D-A7: responsive breakpoints are few

There are breakpoints at 1100px and 800px. There is no handling for very
large windows, high-DPI scaling or short viewports.

Planned change: add a wide-window rule that caps content width, a
short-viewport rule that reduces vertical padding, and a reduced-motion
rule. Preserve the existing sidebar resizer and avatar behavior.

### D-A8: motion is unmanaged

The toggle and shimmer animate, but there is no `prefers-reduced-motion`
handling and no shared duration token.

Planned change: add `--motion-fast` and a reduced-motion block that removes
transitions and the shimmer animation for people who ask for less motion.

## What is deliberately out of scope

- The nano-cube avatar and its canvas are unchanged, as the directive
  requires.
- The reference HTML is immutable. The app will intentionally differ from
  it after this refinement; the visual gate records budgets for that.
- No screen, navigation path, component structure, API contract or backend
  behavior is rewritten. The changes are CSS tokens and targeted rules.
- No third-party asset, font or icon is added. The existing system font
  stack and embedded icons stay.

## Verification plan

1. Baseline screenshots are saved in `docs/visual/baseline-before/`.
2. Apply the refinement in one layered block at the end of the stylesheet.
3. Capture the same eight screens at 1440x900 into `docs/visual/`.
4. Inspect each screen against its baseline.
5. Run the smoke test, the crawler and the visual gate.
6. Save the after screenshots and this audit on E:.
