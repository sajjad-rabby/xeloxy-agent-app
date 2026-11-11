# UI mockup reference

The approved XELOXY UI mockup, kept here as the visual target for WP-B.

## What is in here

| Path | What it is |
|---|---|
| `mockup-bundle.html` | The approved mockup exactly as it was supplied: a design-tool bundle that packs seven screens into one file. |
| `png/` | One PNG per screen, rendered from the bundle at 1200x720. These are the images the real app is compared against. |
| `unpack.js` | The script that unpacks the bundle into `pages/`. Run it to regenerate the per-screen HTML. |
| `pages/` | The seven screens as separate HTML files. Derived from the bundle, so it is not committed. |
| `ASSETS.json` | The index of what the bundle contains. |

## The seven screens

1. Home
2. New chat
3. Tools and MCP
4. Providers and models
5. Connect a provider
6. Local models
7. Permissions

## Rules

- The mockup is a **layout and style target**, not a pixel spec. Its text, names,
  paths, models and numbers are sample content and are never shipped.
- The bundle uses a design-tool format (`x-dc`, `support.js`). It is **not**
  imported into the app. Nothing from it is copied: the app reimplements the
  structure, spacing, colours, component shapes and copy tone independently.
- The mockup's Google Fonts link is not copied. The app bundles its font
  locally or falls back to `system-ui`, and makes no network call without
  consent.
- Every visible difference that remains after the parity pass is logged in
  `docs/UI_DECISIONS.md` with the reason.

## Regenerating the reference

```
node docs/ui-mockup/unpack.js docs/ui-mockup/mockup-bundle.html docs/ui-mockup/pages
```

The PNGs are rendered from the unpacked pages through the running WebView2's
CDP endpoint, so they show exactly what a browser draws.
