# XELOXY design QA report

This is the visual quality report required by V2-D-P6. It records each screen,
the changes made, the visual evidence, responsive and accessibility results,
and remaining issues. Baselines are in `docs/visual/v2d-before/` and the
redesigned captures in `docs/visual/v2d-after/`, both at 1440x900. The layout
repairs that followed are recorded in the V2-D layout repair section below, and
their captures are in `docs/visual/v2d-fixed/`. The typography and control
sizing pass that followed is recorded in its own section below, with its
before and after captures in `docs/screenshots/typography-before/` and
`docs/screenshots/typography-after/`, and its baseline in
`docs/visual/v2e-type/`, which is the current approved baseline for the
comparison gate. The design system is in `docs/DESIGN_SYSTEM.md`.

## Method

The current application was captured as a baseline, then the stylesheet was
replaced with the glass design system while preserving every class selector
the frontend emits. Screens were captured again at the same viewport and
inspected individually. The Rust backend, routes and the nano-cube renderer
were not changed. The avatar's colour constants were recoloured to the teal
brand family at the user's request.

## Screen-by-screen

| Screen | Changes | Evidence |
| --- | --- | --- |
| New session | Ambient-lit workspace, glass composer with teal send button, glass starter cards, refined heading | `v2d-after/new.png` |
| Chat | Glass composer pinned at the bottom, refined message blocks, code/diff surfaces, glass status chip in the header | `v2d-after/chat.png` |
| Skills | List view is now the default; segmented view selector, glass cards, consistent switches and metadata chips | `v2d-after/skills.png` |
| Tools & MCP | Glass connection rows, status chips, refined add-server modal with OAuth section | `v2d-after/tools.png` |
| Dashboard | Glass metric cards, engine/provider status, approvals and tasks on the shared surface | `v2d-after/dash.png` |
| Automations | Schedule hierarchy, enabled switches, run history on glass rows | `v2d-after/auto.png` |
| Board | Glass lists and cards, refined labels, checklist/comment indicators, hover lift | `v2d-after/board.png` |
| Settings | Coherent navigation and setting rows, glass provider cards, reduced nested borders | `v2d-after/settings.png` |
| Avatar | Teal/aqua stage matching the UI, glass seam, glass bar controls and floating glass footer; renderer untouched | `v2d-after/new.png`, `v2d-after/chat.png` |

## Themes

Both themes were captured and inspected. Dark uses a deep blue-black base with
teal/blue ambient light and bright translucent surfaces. Light uses a soft
`#eef2f8` base with the same ambient treatment and white glass surfaces. The
light-theme captures are in `docs/visual/light-new.png`, `light-skills.png`
and `light-chat.png`. The avatar stage stays dark in both themes because its
renderer is preserved; its glass chrome integrates it as a dedicated stage.

## Responsive

A CDP probe set the viewport to 1920x1080, 1440x900, 1366x768, 1280x720 and
1024x700 and walked all eight screens at each size, checking for horizontal
overflow, body overflow and a clipped composer. All sizes reported clean. The
sidebar collapses to a rail below 800px, card grids become single-column below
900px, and the avatar uses its existing minimized presentation at narrow
widths. Windows scaling was exercised through effective viewport sizes rather
than physical monitor resolution.

## Accessibility

Focus rings are defined for all interactive elements. Controls carry labels.
Status uses text plus colour, not colour alone. Reduced-motion rules remove
animation and the shimmer. The type scale keeps metadata at 11px and body at
14px, readable at 150% scaling. Tab order follows the DOM order of the
existing components.

## Functional regression

The full gate passed after the redesign: `cargo fmt --all -- --check`,
`cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace` (976 passed, 0 failed), `cargo build --release
--workspace`, the UI smoke suite (42/42), the crawler (21 screens) and the
secret scan. Live probes confirmed both engines answer through the real
backend and the Skills screen defaults to list view.

## Performance

Backdrop blur is limited to the sidebar, header, composer, popovers, modals and
toasts. Cards, rows and tables use translucent gradients without blur, so the
Arc A380 does not repaint large blurred regions. Ambient gradients are painted
once on fixed layers. Transitions are 120–180ms and reduced motion is honoured.

## V2-D layout repair

The glass rewrite had dropped two base rules from the stylesheet, and the
repairs below put them back and closed the gaps they left open. The captures
are in `docs/visual/v2d-fixed/` and are the approved baseline for the gate.

| Screen | What was wrong | What was changed | Evidence |
| --- | --- | --- | --- |
| Settings | The navigation stacked above the content because the two-column grid rule was lost | The grid was restored at 240px plus a fluid column, the content column scrolls on its own, and the navigation keeps its labels below 800px | `v2d-fixed/settings.png` |
| Board | Four columns did not fit at 1440 and the board scrolled sideways | The list width became fluid between 220px and 340px, so four columns fit at 1440 and above | `v2d-fixed/board.png` |
| Chat | The composer and the transcript had different measures | A shared measure token and gutter now drive both, so their edges line up at every width | `v2d-fixed/chat.png` |
| Automations | The list had its own width and the rows were not aligned | The list uses the standard measure and the status, action and switch columns line up across rows | `v2d-fixed/auto.png` |
| Skills | The list rows sat flush against the card edge, so the titles, descriptions and chips touched the border | The rows carry their own horizontal padding, and the grid view was checked against the same rule | `v2d-fixed/skills.png` |

### Edge audit

A CDP probe walked all 21 screens and measured the distance between every
piece of text and the edge of the surface it belongs to. It measures the text
itself rather than the element box, so a padded cell is not reported as a
defect. The result is zero hits on all 21 screens. The report is in
`docs/visual/edge-audit.json`.

### Geometry audit

The geometry probe measured 105 screen and width combinations across 1920,
1440, 1366, 1280 and 1024 pixels. The settings navigation sits beside its
content on all 14 settings pages at every width, the board fits at 1440 and
above, and the composer and transcript have a zero-pixel difference at every
width. One finding remains and is accepted: at 1024 pixels the board scrolls
192 pixels across its four columns, which is the intended behaviour for a
narrow window. The report is in `docs/visual/geometry-audit.json`.

### Composer defect

The composer kept the words that had already been sent. The send handler
cleared the field after it had awaited the session call, so a redraw during
that wait replaced the textarea and left the captured field pointing at a
detached node. The clear now happens before the first await, and the field and
the store are cleared together. The fix was verified against the running app:
the field reads empty right after Enter and still reads empty when the answer
arrives. The evidence is in `docs/visual/fix-verification.json`.

### Reasoning preference

"Show model reasoning" was checked end to end rather than assumed. The switch
is present on the preferences page, it flips, the backend holds
`show_reasoning`, the value comes back when the screen is left and opened
again, and the setting was restored to the value it was found with. The
backend keeps the trace with the message and returns it with the answer, and
the transcript shows it behind the "Thought" control.

### Gate after the repair

`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D
warnings`, `cargo test --workspace` (976 passed, 0 failed), `cargo build
--release --workspace`, the UI smoke suite (42/42), the crawler (21 screens),
the edge audit (0 hits on 21 screens), the geometry audit (105 combinations,
1 accepted finding) and the secret scan all passed. The comparison against
the new baseline is 0% on all eight screens.

## Typography and control sizing

The directive asks for a typography refinement, a button and control sizing
pass, a denser professional desktop layout, and a screenshot-based acceptance
record. The work was measured on the running app rather than read off the
stylesheet, because the stylesheet says what was asked for and the screen says
what the person gets.

Two tools were written for it and both are in the repository:

- `tools/ui-type/measure.js` walks all 21 screens and records the computed
  type of every piece of text and the real box of every button, field and
  control. It writes `docs/visual/type-audit-before.json` and
  `docs/visual/type-audit-after.json`.
- `tools/ui-type/responsive.js` puts the app through seven window sizes and
  three display scalings and fails if the page scrolls sideways, if a control
  is smaller than 24px in either direction, if a word is cut off, or if the
  walk did not reach the screen it meant to measure.

The before and after captures of every screen are in
`docs/screenshots/typography-before/` and `docs/screenshots/typography-after/`,
and the narrow-window captures are in `docs/screenshots/responsive/`. The
committed responsive captures are the two narrow widths and the 150% scaling,
which are the ones that carry information the after set does not; the tool
writes all forty, and the report covers every combination.

### What was oversized, and what changed

| What | Before | After | Why |
| --- | --- | --- | --- |
| Page title in the header bar | 15px at weight **900** | 15px at weight 700 | The title is a `<b>` inside a 600-weight bar, and the browser's `bolder` resolves to 900. 900 is not a step on the scale. `b` and `strong` are now pinned to `--fw-bold`. |
| "Try the voice" button | **55px** tall, label wrapped to "Try the" / "voice" | 32px, one line | The field beside it had `width:100%` inside a flex row and squeezed the button. A field in a row now takes the room that is left over, and a button never wraps its label. |
| Starter prompt cards | 55px and 73px | 47px and 65px | Card padding is a token now (12 by 14px) instead of a blanket 16px. The taller card holds three lines of text and is content-driven. |
| Secondary buttons | 37.5px | 33.5px | Padding is a token (6 by 14px) and the height follows the type. |
| Primary buttons | 35.5px | 32px | Same tokens. |
| Inputs and selects | 37.5px | 33.5px | Same tokens. The date and time fields were 35.5px because Chromium gives them a taller inner box; the padding takes those two pixels back so a row of fields lines up. |
| Chips | 30px | 28px | The chip is the small control size. |
| Switches | 22px | 24px | 24px is the WCAG 2.2 minimum target size. |
| Icon buttons with no class | **23px** tall, 16px wide in the folded rail | 28px square | Eight buttons had no size rule at all and fell back to the browser's own. They now carry `.ib`, a 28px square around a 16px glyph. |
| The send button | 44 by 32.5px | 32 by 32px | A primary button that holds one glyph is square, so it reads as an icon button. |
| The grid and list toggle | 46 by 34.5px | 28 by 28px | Same: an icon-only button is a square. |
| The header bar | 52px | 46px | `--bar-h`. |
| The settings navigation | 240px | 224px | The labels fit in less room, and the content column gets more. |
| The settings content padding | 32px | 24px | `--s-6`. |
| Dialogs | 480px wide, 20px padding | 440px wide, 16px padding | A dialog is a task, not a page. |
| Uppercase group labels | tracked at 0.08em | tracked at 0.04em | A label tracked too widely reads as a different word. |

The type scale itself was not changed. It was already a scale; what was
missing was that some elements were not on it. After the pass the only sizes
on the screens are 11, 12, 13, 14, 15 and 20px, the only weights are 400, 500,
600 and 700, and every line height follows a token.

### Density

The layout is tighter without losing hierarchy: the header bar is 6px
shorter, the settings content padding is 8px smaller on each side, the
settings navigation is 16px narrower, the board padding is 4px smaller, the
avatar bar buttons are 2px smaller and the toast is 4px shorter. The cards
keep their titles and their descriptions; only the air around them went.

### The narrow window

The first responsive pass found a real defect. The sidebar folded to icons at
800px, and in the folded rail the search and the notifications were pushed
out of the column, the workspace names were gone and each workspace row
collapsed to a 16px-wide target. The fold now happens below 700px instead,
the rail is 72px, the brand row becomes a short column so the logo, the
search and the notifications are each centred and reachable, a workspace is a
32px square carrying its colour dot, and the workspace menu is on the right
click, the same as a session row.

The alarm card was also capped at `min(300px, 100vw - 32px)`, because at a
640px window it covered most of the work area.

### Responsive results

`tools/ui-type/responsive.js` checked 1920x1080, 1440x900, 1366x768,
1280x720, 1024x768, 800x600 and 640x480, and 1366x768 at 100%, 125% and 150%
display scaling, on the new session, dashboard, board and settings screens.
That is 40 combinations. The result is **0 problems**: no sideways scroll, no
control under 24px, no clipped word, and every walk reached the screen it
meant to measure. The report is in `docs/visual/responsive-check.json`.

### Gate after the pass

`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D
warnings`, `cargo test --workspace` (1036 passed, 0 failed, 2 ignored),
`cargo build --release -p xeloxy-desktop`, the UI smoke suite (44/44), the
crawler (21 screens, nothing wrong) and the secret scan all passed.

The visual comparison against the previous approved baseline
(`docs/visual/v2d-fixed/`) now differs by 3.4% to 29.2% on the main area,
which is the point of the pass: the pixels moved on purpose. The previous
baseline was **not** overwritten. The new state was captured into a new
baseline, `docs/visual/v2e-type/`, and the comparison against it is 0% on all
eight screens. The before and after captures are in the repository, so the
difference can be read rather than taken on trust.

## Remaining issues

- The visual comparison now intentionally differs from the immutable reference
  prototype; the gate uses the approved refined baseline via `--baseline-dir`.
  This is expected for a redesign the directive explicitly requested.
- The avatar stage remains dark in light theme because its renderer and
  materials are preserved; only its chrome is themed.
- A Task Manager screenshot with the person present remains on the Needs-user
  list; the programmatic process-tree evidence is in
  `docs/INSTALLED_BUILD_EVIDENCE.md`.
