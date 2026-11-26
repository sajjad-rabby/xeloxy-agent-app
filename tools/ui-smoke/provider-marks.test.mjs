// Provider mark resolution tests.
//
// Run from the repository root:
//   node --test tools/ui-smoke/provider-marks.test.mjs

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";

const moduleUrl = new URL(
  "../../crates/xeloxy-ui/src/assets/modules/provider-marks.js",
  import.meta.url,
);
const source = await readFile(moduleUrl, "utf8");
const { providerBrand, providerMark } = await import(moduleUrl.href);

test("a known provider resolves to its licensed local mark", () => {
  const brand = providerBrand({ id: "openai", n: "OpenAI" });
  assert.equal(brand.kind, "licensed");
  assert.equal(brand.source, "simple-icons:openai");
  assert.match(brand.body, /^<path\b/);
  assert.doesNotMatch(brand.body, /https?:/i);
});

test("a licensed mark takes precedence over the local fallback", () => {
  const brand = providerBrand({ id: "ollama", n: "Ollama", local: true });
  assert.equal(brand.kind, "licensed");
  assert.equal(brand.source, "simple-icons:ollama");
});

test("an unknown local provider gets the original local-runtime mark", () => {
  const brand = providerBrand({
    id: "laya-lai",
    n: "Laya / Local Agent Intelligence",
    local: true,
  });
  assert.equal(brand.kind, "local");
  assert.equal(brand.source, "xeloxy:local-runtime");
  assert.match(brand.body, /currentColor/);
});

test("an unknown remote provider gets a deterministic accessible monogram", () => {
  const first = providerBrand({ id: "acme-ai", n: "Acme AI" });
  const second = providerBrand({ id: "acme-ai", n: "Acme AI" });
  assert.equal(first.kind, "monogram");
  assert.equal(first.source, "xeloxy:monogram");
  assert.equal(first.initial, "A");
  assert.match(first.color, /^#[0-9a-f]{6}$/i);
  assert.deepEqual(first, second);
});

test("provider markup escapes names and never asks for a remote asset", () => {
  const markup = providerMark({ id: "unknown<&", n: '<Acme "AI">' });
  const amp = String.fromCharCode(38);
  assert.ok(markup.includes(`${amp}lt;Acme ${amp}quot;AI${amp}quot;${amp}gt;`));
  assert.doesNotMatch(markup, /<Acme/);
  assert.doesNotMatch(source, /https?:\/\//i);
  assert.doesNotMatch(source, /\bfetch\s*\(/i);
  assert.doesNotMatch(source, /url\s*\(/i);
});
