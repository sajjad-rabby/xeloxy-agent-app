/* The new-session screen: a centered prompt, the composer, four starter
   cards, and the note that a starter only fills the composer. */

import { state, currentWorkspace } from "../state.js";
import { composer } from "../components/composer.js";
import { escapeHtml } from "../dom.js";

const STARTERS = ["Plan a project", "Write or fix code", "Draft a document", "Summarize a file"];

export function newView() {
  const workspace = currentWorkspace();
  return `<div class="hd"><b>New session</b><span class="mu">· ${escapeHtml(workspace?.n || "")}</span></div><div class="body" style="display:grid;place-items:center"><div class="wrap" style="text-align:center;width:100%"><h1 style="font-weight:600;margin:0 0 22px">What do you need done?</h1>${composer()}<div class="g2" style="text-align:left;margin-top:14px">${STARTERS.map(
    (starter) => `<button class="cd pad" data-a="starter" data-v="${starter}">${starter}</button>`,
  ).join("")}</div><div class="mu sm" style="margin-top:8px">Starter prompts only fill the composer. The session is created when you send.</div></div></div>`;
}
