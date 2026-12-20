/* New session. Starters are draft prefixes, never an implicit send. */

import { state, currentTheme, currentWorkspace } from "../state.js";
import { composer } from "../components/composer.js";
import { ic } from "../components/icons.js";
import { callControls } from "../components/avatar-panel.js";
import { escapeHtml } from "../dom.js";

const STARTERS = [
  ["plan", "Plan a project"],
  ["code", "Write or fix code"],
  ["write", "Draft a document"],
  ["file", "Summarize a file"],
];

/* A small two-ink landscape. The paper is the page background in either theme. */
export const landscape = `<svg class="landscape" viewBox="0 0 360 104" aria-hidden="true" fill="none" stroke="currentColor" stroke-linejoin="round" stroke-linecap="round">
  <defs>
    <pattern id="hatching" width="3" height="4" patternUnits="userSpaceOnUse" patternTransform="rotate(34)">
      <path d="M1 0v4" stroke-width="1.15"/>
    </pattern>
  </defs>
  <circle cx="206" cy="36" r="23" fill="currentColor" stroke="none"/>
  <path opacity=".5" d="M72 32h20m5 0h17m-25-5h15m135 1h31m-20-5h12m-6 10h28M46 45h32m-13-5h7"/>
  <path d="m148 20 4 2 5-4m-25 8 4 1 4-3m23-13 3 1 3-2" stroke-width="1.4"/>
  <g fill="var(--bg-base)">
    <path d="m30 76 36-14 7 1 16-7 9 1 26-18 14 12 9-3 22 10 21-14 6 2 13-9 7 6 5-1 24 17 17-6 23 12 14 1 29 11" />
    <path d="m123 40 15 12 9-3 22 10-16 13-46-4zm86-2-9 16-17 13 56-6-16-16-9 1z" fill="url(#hatching)" stroke="none"/>
    <path d="m6 79 41-5 18-7 14 2 19-8 8-1 21-11 7 1 19-17 7 7 4 1 10 11 6-1 15 14 26-8 17-12 6 1 11-8 9 10 9 2 17 13 13 2 15 8 34 6z"/>
  </g>
  <path fill="url(#hatching)" stroke="none" d="m153 33 7 7 4 1 10 11 6-1 15 14 12 5-35 5-30-6 8-16-8 4zm102 5 9 10 9 2 17 13 13 2 15 8-60-3-14-4 13-14-9 3zM47 74l32-5 19-8 8-1 21-11-24 18-26 9z"/>
  <path d="m88 72 19-8 7-5m-6 12 21-16 5 1 17-20-8 16-15 17m5-3 5-7m22-16 7 13 6 3 5 6m40 4 19-16 6-2 10-10-10 16-16 12m32-22 6 10 12 7" stroke-width=".85"/>
  <path fill="currentColor" stroke="none" d="m26 79 40-6 13 2 14-4 9 1 21-6 11 1 13-6 16 5 10 1 14 7 21-7 8 1 16-6 10 2 8-4 15 6 7-1 13 5 9-1 19 7 29 3H219l-12-4-34 3-17-5-24 3-15 3z"/>
  <path d="M14 79h333m-298 4h79m10 0h11m16 0h54m18 0h64M86 87h19m10 0h59m27 0h8m7 0h44m-126 4h20m20 0h52m-73 4h42m-19 4h11" opacity=".65"/>
</svg>`;

export function newView() {
  const workspace = escapeHtml(currentWorkspace()?.n || "No workspace");
  const nextTheme = currentTheme() === "light" ? "dark" : "light";
  const switchLabel = `Switch to ${nextTheme} theme`;
  return `<header class="hd session-header">
    <b>New session</b><span class="separator" aria-hidden="true">/</span>
    <span class="session-folder" title="${workspace}">${workspace}</span>
    <button class="ib" data-a="th" data-v="${nextTheme}" title="${switchLabel}" aria-label="${switchLabel}">${ic(nextTheme === "light" ? "sun" : "moon")}</button>
    ${callControls()}
  </header>
  <div class="body session-body">
    <div class="wrap session-start">
      ${landscape}
      <h1>What do you need done?</h1>
      ${composer()}
      <div class="starters" role="group" aria-label="Starter prompts">
        ${STARTERS.map(([icon, label]) => `<button data-a="starter" data-v="${label}">${ic(icon)}${label}${ic("insert")}</button>`).join("")}
      </div>
      <p class="starter-note">Edit any prompt. Your session starts when you send.</p>
    </div>
  </div>`;
}
