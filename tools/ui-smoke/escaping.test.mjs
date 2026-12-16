// Markup-escaping tests for values that come from a provider catalog, a
// workspace folder, or an MCP server rather than from XELOXY itself.
//
// Run from the repository root:
//   node --test tools/ui-smoke/escaping.test.mjs

import assert from "node:assert/strict";
import test from "node:test";

const { modelRow } = await import(
  new URL(
    "../../crates/xeloxy-ui/src/assets/modules/model-list.js",
    import.meta.url,
  ).href
);

const HOSTILE = 'x"><svg onload=alert(1)>';

test("a hostile model id cannot break out of the data-v attribute", () => {
  const html = modelRow({ id: HOSTILE, n: "Model", p: "Provider" });
  assert.ok(!html.includes("<svg"), html);
  assert.ok(html.includes("x&quot;&gt;&lt;svg"), html);
});

test("a hostile model name and provider stay text", () => {
  const html = modelRow({ id: "m", n: HOSTILE, p: HOSTILE });
  assert.ok(!html.includes("<svg"), html);
});
