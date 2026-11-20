/* The chat screen: the header, the transcript and the composer. */

import { state, chatTitle, currentModel } from "../state.js";
import { composer } from "../components/composer.js";
import { ic } from "../components/icons.js";
import { escapeHtml } from "../dom.js";

/* One transcript block. */
function block(message, index) {
  if (message.k === "me") {
    return `<div style="align-self:flex-end;background:var(--hv);padding:10px 14px;border-radius:14px;max-width:80%">${escapeHtml(message.t)}</div>`;
  }
  if (message.k === "ai") {
    /* A trace the model exposed is shown only when the person asked for it.
       It stays a collapsed block they can open, and is never spoken as the
       answer. */
    const reasoning =
      message.reasoning && state.t.reason
        ? `<div style="margin-bottom:6px"><button class="mu" data-a="to" data-v="${index}">Thought <span style="display:inline-block;transform:rotate(${message.o ? -90 : 90}deg)">${ic("ch")}</span></button>${message.o ? `<div class="mu" style="padding:4px 0 0 8px;white-space:pre-wrap">${escapeHtml(message.reasoning)}</div>` : ""}</div>`
        : "";
    if (message.error) {
      return `${reasoning}<div class="er" style="line-height:1.6">${escapeHtml(message.t)}</div>`;
    }
    return `${reasoning}<div style="line-height:1.6">${escapeHtml(message.t)}</div>`;
  }
  if (message.k === "think") {
    return `<div><button class="mu" data-a="to" data-v="${index}">${message.d ? "Thought" : '<span class="sh">Thinking…</span>'} <span style="display:inline-block;transform:rotate(${message.o ? -90 : 90}deg)">${ic("ch")}</span></button>${message.o || !message.d ? `<div class="mu" style="padding:4px 0 0 8px">${escapeHtml(message.t)}</div>` : ""}</div>`;
  }
  if (message.k === "read") {
    return `<div>${message.d ? '<span class="mu">Read</span>' : '<span class="sh">Reading…</span>'} <code class="chip">${escapeHtml(message.f)}</code></div>`;
  }
  return `<div>${message.d ? '<span class="mu">Edited</span>' : '<span class="sh">Editing…</span>'} <code class="chip">${escapeHtml(message.f)}</code><pre><span class="mu">@@ index_path()</span>
<span class="r">- let idx = default_profile_root().join("vault-index.txt");</span>
<span class="a">+ let idx = self.index_dir.clone().unwrap_or_else(default_profile_root);</span>
<span class="a">+ // tests pass a temporary directory here</span></pre></div>`;
}

export function chatView() {
  const [title, workspace] = chatTitle();
  const model = currentModel();
  const engine = state.engine === "Rig" ? "Rig" : "OpenCode";
  /* The answer as it arrives is shown under the messages, so the person
     reads it while the engine is still making it. */
  const live = state.streamText
    ? `<div style="line-height:1.6">${escapeHtml(state.streamText)}</div>`
    : "";
  /* The camera preview lives only while the camera is on. The stream is set
     on the element after each draw, so the video keeps playing across a
     redraw. */
  const camera = state.camOn
    ? `<div class="cd pad" style="margin-bottom:10px"><div class="row"><b>Camera</b><span class="sp"></span><button class="ol" data-a="attach">Attach frame</button><button class="ol" data-a="cam">Turn off</button></div><video id="cam-preview" autoplay playsinline muted style="width:100%;max-height:240px;background:#000;border-radius:8px;margin-top:8px"></video>${state.pendingFrame ? '<div class="mu sm" style="margin-top:6px">A frame is attached to your next message.</div>' : ""}</div>`
    : "";
  return `<div class="hd"><b>${escapeHtml(title)}</b><span class="mu">· ${escapeHtml(workspace)}</span><span class="sp"></span><span class="chip"><span class="dot" style="background:var(--ok)"></span>${engine} · Model ready</span></div>
<div class="body"><div class="wrap" style="display:flex;flex-direction:column;gap:14px">${state.msgs.map(block).join("")}${live}</div></div>${composer()}`;
}
