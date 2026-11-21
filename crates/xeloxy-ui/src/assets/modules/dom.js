/* Small DOM helpers. Nothing here knows about XELOXY. */

export const $ = (selector, root = document) => root.querySelector(selector);
export const $$ = (selector, root = document) => [...root.querySelectorAll(selector)];

/* Escape text that goes into markup.
   The entity strings are built from character codes so that they cannot be
   mangled by an editor or a transfer. */
const AMP = String.fromCharCode(38);
const LT = String.fromCharCode(60);
const GT = String.fromCharCode(62);
const QUOTE = String.fromCharCode(34);
const APOSTROPHE = String.fromCharCode(39);

export function escapeHtml(value) {
  return String(value ?? "")
    .split(AMP).join(AMP + "amp;")
    .split(LT).join(AMP + "lt;")
    .split(GT).join(AMP + "gt;")
    .split(QUOTE).join(AMP + "quot;")
    .split(APOSTROPHE).join(AMP + "#39;");
}

/* Capitalise the first letter of a word.
   The backend writes effort levels in lower case ("high"), because that is
   what the provider takes. The screen shows them the way a person writes
   them ("High"). */
export function titleCase(value) {
  return value ? value.charAt(0).toUpperCase() + value.slice(1) : value;
}

/* A size in bytes, as the interface shows it. */
export function sizeLabel(bytes) {
  const value = Number(bytes) || 0;
  if (value >= 1024 * 1024) return `${(value / (1024 * 1024)).toFixed(1)} MB`;
  if (value >= 1024) return `${Math.round(value / 1024)} KB`;
  return `${value} bytes`;
}

/* A shortcut key, as the interface shows it.
   The backend keeps the key in one shape ("ctrl+1"), so the screen can
   always write it the same way. */
export function shortcutLabel(key) {
  return String(key || "")
    .split("+")
    .map((part) => (part === "ctrl" ? "Ctrl" : part.toUpperCase()))
    .join("+");
}

/* A delegated listener: one listener on a container, matched by selector. */
export function delegate(root, type, selector, handler) {
  root.addEventListener(type, (event) => {
    const target = event.target.closest(selector);
    if (target && root.contains(target)) handler(event, target);
  });
}

/* Replace the contents of a node. */
export function fill(node, html) {
  if (node) node.innerHTML = html;
}
