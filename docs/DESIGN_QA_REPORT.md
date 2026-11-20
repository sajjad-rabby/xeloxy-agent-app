# XELOXY design QA report

This is the visual quality report required by V2-D-P6. It records each screen,
the changes made, the visual evidence, responsive and accessibility results,
and remaining issues. Baselines are in `docs/visual/v2d-before/` and the
redesigned captures in `docs/visual/v2d-after/`, both at 1440x900. The design
system is in `docs/DESIGN_SYSTEM.md`.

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

## Remaining issues

- The visual comparison now intentionally differs from the immutable reference
  prototype; the gate uses the approved refined baseline via `--baseline-dir`.
  This is expected for a redesign the directive explicitly requested.
- The avatar stage remains dark in light theme because its renderer and
  materials are preserved; only its chrome is themed.
- A Task Manager screenshot with the person present remains on the Needs-user
  list; the programmatic process-tree evidence is in
  `docs/INSTALLED_BUILD_EVIDENCE.md`.
