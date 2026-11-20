/* The mark for a model.

   A model carries the mark of its own family, not the mark of the provider
   that happens to serve it: a Qwen model served by Ollama shows the Qwen
   mark, because the family is what the person recognises.

   The marks are simple original shapes drawn in the family's own colour.
   At 22 pixels the colour is what tells two marks apart, so the shape is
   kept plain and the colour is chosen to read against white. A family that
   is not known falls back to the first letter of the model's own name,
   which is what the reference does. */

const FAMILIES = [
  {
    key: "nemotron",
    match: /nemotron/,
    color: "#4d7c0f",
    glyph: '<path d="M6 18V6l12 12V6" fill="none" stroke="#fff" stroke-width="2.6" stroke-linejoin="round" stroke-linecap="round"/>',
  },
  {
    key: "llama",
    match: /llama/,
    color: "#1d4ed8",
    glyph: '<path d="M4 18v-5a4 4 0 0 1 8 0v5M12 18v-5a4 4 0 0 1 8 0v5" fill="none" stroke="#fff" stroke-width="2.4" stroke-linecap="round"/>',
  },
  {
    key: "gemma",
    match: /gemma/,
    color: "#0f766e",
    glyph: '<path d="M12 3.5l2.1 6.4 6.4 2.1-6.4 2.1-2.1 6.4-2.1-6.4L3.5 12l6.4-2.1z" fill="#fff"/>',
  },
  {
    key: "mistral",
    match: /mistral/,
    color: "#c2410c",
    glyph: '<path d="M4 18V6l4.5 6L13 6v12" fill="none" stroke="#fff" stroke-width="2.6" stroke-linejoin="round" stroke-linecap="round"/>',
  },
  {
    key: "qwen",
    match: /qwen/,
    color: "#6d4aff",
    glyph: '<circle cx="10.5" cy="10.5" r="6" fill="none" stroke="#fff" stroke-width="2.4"/><path d="M15 15l4.5 4.5" stroke="#fff" stroke-width="2.4" stroke-linecap="round"/>',
  },
  {
    key: "phi",
    match: /phi/,
    color: "#0078d4",
    glyph: '<circle cx="12" cy="12" r="5" fill="none" stroke="#fff" stroke-width="2.4"/><path d="M12 4v16" stroke="#fff" stroke-width="2.4" stroke-linecap="round"/>',
  },
  {
    key: "glm",
    match: /glm/,
    color: "#2563eb",
    glyph: '<path d="M13.5 3L6.5 13.5H11L10 21l7.5-10.5H13z" fill="#fff"/>',
  },
  {
    key: "minimax",
    match: /minimax/,
    color: "#b45309",
    glyph: '<circle cx="12" cy="12" r="7" fill="none" stroke="#fff" stroke-width="2.4"/><circle cx="12" cy="12" r="2.6" fill="#fff"/>',
  },
  {
    key: "kimi",
    match: /kimi|moonshot/,
    color: "#6d28d9",
    glyph: '<path d="M16.5 4.5a8.5 8.5 0 1 0 3 11.5A7.5 7.5 0 0 1 16.5 4.5z" fill="#fff"/>',
  },
  {
    key: "deepseek",
    match: /deepseek/,
    color: "#4338ca",
    glyph: '<path d="M3 14.5c3-4.5 6-4.5 9 0s6 4.5 9 0" fill="none" stroke="#fff" stroke-width="2.4" stroke-linecap="round"/>',
  },
  {
    key: "stepfun",
    match: /stepfun|step-/,
    color: "#334155",
    glyph: '<path d="M5 18v-5h5V8h5V3" fill="none" stroke="#fff" stroke-width="2.4" stroke-linejoin="round" stroke-linecap="round"/>',
  },
  {
    key: "snowflake",
    match: /snowflake|arctic/,
    color: "#0369a1",
    glyph: '<path d="M12 3v18M4.2 7.5l15.6 9M19.8 7.5l-15.6 9" stroke="#fff" stroke-width="2" stroke-linecap="round"/>',
  },
  {
    key: "poolside",
    match: /poolside|laguna/,
    color: "#be123c",
    glyph: '<path d="M12 3c4 5 6 7.6 6 10.4A6 6 0 0 1 6 13.4C6 10.6 8 8 12 3z" fill="#fff"/>',
  },
  {
    key: "bigcode",
    match: /bigcode|starcoder/,
    color: "#475569",
    glyph: '<path d="M9 7L4 12l5 5M15 7l5 5-5 5" fill="none" stroke="#fff" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>',
  },
  {
    key: "maternion",
    match: /maternion|spark/,
    color: "#b91c1c",
    glyph: '<path d="M12 2.5l2.1 7.4 7.4 2.1-7.4 2.1-2.1 7.4-2.1-7.4L2.5 12l7.4-2.1z" fill="#fff"/>',
  },
  {
    key: "muse",
    match: /muse/,
    color: "#0f766e",
    glyph: '<path d="M5 16c3-6 11-6 14 0" fill="none" stroke="#fff" stroke-width="2.4" stroke-linecap="round"/><circle cx="12" cy="9" r="2" fill="#fff"/>',
  },
  {
    key: "cosmos",
    match: /cosmos/,
    color: "#7c3aed",
    glyph: '<circle cx="12" cy="12" r="3.2" fill="#fff"/><ellipse cx="12" cy="12" rx="9" ry="4" fill="none" stroke="#fff" stroke-width="1.8" transform="rotate(-25 12 12)"/>',
  },
  {
    key: "riva",
    match: /riva/,
    color: "#0891b2",
    glyph: '<path d="M6 10v4M10 7v10M14 9v6M18 11v2" stroke="#fff" stroke-width="2.4" stroke-linecap="round"/>',
  },
  {
    key: "nvidia",
    match: /nvidia/,
    color: "#1a7a37",
    glyph: '<path d="M2.5 12S6 6.5 12 6.5 21.5 12 21.5 12 18 17.5 12 17.5 2.5 12 2.5 12z" fill="none" stroke="#fff" stroke-width="2"/><circle cx="12" cy="12" r="2.6" fill="#fff"/>',
  },
];

/* The mark for a local model whose family is not known: the local runtime
   itself, so the row still says where the model runs. */
const LOCAL_RUNTIME = {
  key: "local",
  color: "#1f2937",
  glyph: '<path d="M7 9l4 3-4 3M13 15h4" fill="none" stroke="#fff" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/>',
};

/* The text that names the model, without the size the runtime adds. */
function modelName(model) {
  return model.model || model.n || model.id || "";
}

/* The family a model belongs to, or null when it is not known. */
export function modelFamily(model) {
  const name = `${modelName(model)} ${model.n || ""}`.toLowerCase();
  for (const family of FAMILIES) {
    if (family.match.test(name)) return family;
  }
  return null;
}

/* The mark for a model, as the markup that goes in the row. */
export function modelMark(model) {
  const family = modelFamily(model);
  if (family) {
    return `<span class="logo mk" style="width:22px;height:22px;background:${family.color}" title="${family.key}"><svg viewBox="0 0 24 24" aria-hidden="true">${family.glyph}</svg></span>`;
  }
  if (model.local) {
    return `<span class="logo mk" style="width:22px;height:22px;background:${LOCAL_RUNTIME.color}" title="local"><svg viewBox="0 0 24 24" aria-hidden="true">${LOCAL_RUNTIME.glyph}</svg></span>`;
  }
  const letter = (model.n || modelName(model) || "?").trim().charAt(0).toUpperCase();
  return `<span class="logo" style="width:22px;height:22px;font-size:11px;background:var(--hv);color:var(--tx)">${letter}</span>`;
}
