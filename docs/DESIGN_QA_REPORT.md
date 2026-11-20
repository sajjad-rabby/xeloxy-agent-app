# XELOXY design QA report

This is the visual quality report required by V2-D-P6. It records each screen,
the changes made, the visual evidence, responsive and accessibility results,
and remaining issues. Baselines are in `docs/visual/v2d-before/` and the
redesigned captures in `docs/visual/v2d-after/`, both at 1440x900. The layout
repairs that followed are recorded in the V2-D layout repair section below, and
their captures are in `docs/visual/v2d-fixed/`, which is the current approved
baseline for the comparison gate. The design system is in
`docs/DESIGN_SYSTEM.md`.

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

## Remaining issues

- The visual comparison now intentionally differs from the immutable reference
  prototype; the gate uses the approved refined baseline via `--baseline-dir`.
  This is expected for a redesign the directive explicitly requested.
- The avatar stage remains dark in light theme because its renderer and
  materials are preserved; only its chrome is themed.
- A Task Manager screenshot with the person present remains on the Needs-user
  list; the programmatic process-tree evidence is in
  `docs/INSTALLED_BUILD_EVIDENCE.md`.
