/* The modals that are not tied to one screen: provider, models, workspace,
   delete and camera. */

import { state, currentModel, effortLabel } from "../state.js";
import { ic } from "../components/icons.js";
import { escapeHtml, shortcutLabel, sizeLabel, titleCase } from "../dom.js";
import { modelListHtml, modelRow } from "../model-list.js";
import { providerMark } from "../provider-marks.js";
import { subagentDetailHtml } from "../subagents.js";

/* Connect a provider. */
export function provModal() {
  const connected = state.prov
    .map(
      (provider) => `<div class="sr provider-row" style="padding:8px 0"><div class="provider-identity">${providerMark(provider, 32)}<div><b>${escapeHtml(provider.n)}</b><div class="mu sm">${escapeHtml(provider.d || "Ready to use")}</div></div></div></div>`,
    )
    .join("");
  const available = state.allp
    .map(
      (provider) => `<div class="sr provider-row" style="padding:8px 0"><div class="provider-identity">${providerMark(provider, 32)}<div><b>${escapeHtml(provider.n)}</b><div class="mu sm">${provider.local ? "Runs on this device" : "Paste an API key"}</div></div></div><button class="ol" data-a="pc" data-v="${escapeHtml(provider.id)}">Connect</button></div>`,
    )
    .join("");

  return `<div class="md" style="padding:0"><div class="row" style="padding:20px 20px 8px"><div><b style="font-size:16px">Connect a provider</b><div class="mu sm">Adds a key to this device only.</div></div><span class="sp"></span><button data-a="mx" aria-label="Close">×</button></div><div style="padding:0 20px"><input class="in" placeholder="Filter providers by name or ID"></div><div style="padding:8px 20px;max-height:340px;overflow:auto"><div class="grp row" style="padding-left:0">On this device<span class="sp"></span>${state.prov.length}</div>${connected}<div class="grp row" style="padding-left:0">Available to add<span class="sp"></span>${state.allp.length}</div>${available}</div><div class="mu sm" style="padding:12px 20px;border-top:1px solid var(--ln)">Keys stay on this device, stored in the vault and shown masked.</div></div>`;
}

/* The models window. */
export function modelsModal() {
  const model = currentModel();
  const query = state.q.toLowerCase();
  const found = state.models.filter((item) => `${item.n}${item.p}`.toLowerCase().includes(query));
  const pinned = found.filter((item) => state.mpin.includes(item.id));
  const rest = found.filter((item) => !state.mpin.includes(item.id));

  return `<div class="md"><div class="row"><b style="font-size:16px">Models</b><span class="sp"></span><button data-a="mx" aria-label="Close">×</button></div><input class="in" style="margin:12px 0" data-a="mq" placeholder="Search models…" value="${escapeHtml(state.q)}"><div style="max-height:220px;overflow:auto">${pinned.length ? '<div class="grp" style="padding-left:0">Pinned</div>' : ""}${pinned.map(modelRow).join("")}${modelListHtml(rest)}</div><details open style="margin-top:12px"><summary><b>Advanced options</b></summary>${model?.e.length ? `<div class="sr"><b>Effort</b><span class="mu">${effortLabel()}</span></div><div class="row" style="flex-wrap:wrap">${model.e
    .map(
      (effort) =>
        `<button class="chip" data-a="se2" data-v="${escapeHtml(effort)}" style="${(state.eff[state.model] || "") === effort ? "background:var(--hv)" : ""}">${escapeHtml(titleCase(effort))}</button>`,
    )
    .join("")}</div>` : '<div class="mu sm" style="padding:8px 0">This model has no effort levels.</div>'}</details><div class="row" style="margin-top:16px"><button class="pr mu" data-a="sub" data-v="providers" style="width:auto">Connect more providers</button><span class="sp"></span><button class="ol" data-a="sub" data-v="providers">My model connections</button><button class="pb" data-a="mx">Done</button></div></div>`;
}

/* Create a workspace. Only local folders exist today, so the sheet opens on
   the folder pick instead of a one-option “type” step. */
export function wsModal() {
  const folder = state.folder || "";
  const ready = !!folder;
  const name = folder.split(/[\\/]/).filter(Boolean).pop() || "";

  return `<div class="md ws-md">
    <header class="ws-md-head">
      <div>
        <b>Create workspace</b>
        <p>Choose a folder on this computer. Sessions in this workspace can read and edit files there — writes still ask first.</p>
      </div>
      <button data-a="mx" aria-label="Close">×</button>
    </header>
    <div class="ws-md-body">
      <section class="ws-md-pick">
        <div class="ws-md-pick-copy">
          <span class="ws-md-icon" aria-hidden="true">${ic("folder")}</span>
          <div>
            <b>${ready ? escapeHtml(name) : "No folder selected"}</b>
            <p class="mu sm" title="${escapeHtml(folder)}">${ready ? escapeHtml(folder) : "Pick the project folder you want XELOXY to work in."}</p>
          </div>
        </div>
        <button class="${ready ? "ol" : "pb"}" data-a="wpick">${ready ? "Change folder" : "Choose folder"}</button>
      </section>
      <section class="ws-md-perms">
        <b>What XELOXY can do here</b>
        <ul>
          <li><span>✓</span><span>Read files you put in the folder</span></li>
          <li><span>✓</span><span>Create and edit files (writes still ask first)</span></li>
          <li><span>✓</span><span>Work with docs, spreadsheets and images in the folder</span></li>
        </ul>
      </section>
    </div>
    <footer class="ws-md-foot">
      <button class="ol" data-a="mx">Cancel</button>
      <span class="sp"></span>
      <button class="pb" data-a="wcreate"${ready ? "" : " disabled"} aria-disabled="${ready ? "false" : "true"}">Create workspace</button>
    </footer>
  </div>`;
}

/* Delete a chat, or a list. */
export function delModal() {
  const isList = state.del && typeof state.del === "object";
  if (isList && state.del.kind === "mcp") {
    return `<div class="md"><b style="font-size:16px">Remove this server?</b><p class="mu">${escapeHtml(state.del.name || "This server")} is removed from this computer. Its token, if it had one, is deleted with it.</p><div class="row"><span class="sp"></span><button class="ol" data-a="mx">Cancel</button><button class="pb" data-a="dok">Remove</button></div></div>`;
  }
  if (isList) {
    return `<div class="md"><b style="font-size:16px">Delete this list?</b><p class="mu">This removes the list and the cards in it.</p><div class="row"><span class="sp"></span><button class="ol" data-a="mx">Cancel</button><button class="pb" data-a="dok">Delete</button></div></div>`;
  }
  return `<div class="md"><b style="font-size:16px">Delete this chat?</b><p class="mu">This removes the conversation from this device.</p><div class="row"><span class="sp"></span><button class="ol" data-a="mx">Cancel</button><button class="pb" data-a="dok">Delete</button></div></div>`;
}

/* The transcript of one child agent. */
export function subagentModal() {
  const detail = state.subagentDetail || {};
  const child = detail.child || {};
  return `<div class="md" style="width:min(680px,94vw)"><div class="row"><b style="font-size:16px">${escapeHtml(child.agent || "Agent")}</b><span class="sp"></span><button data-a="mx" aria-label="Close">×</button></div><div class="mu sm" style="margin-top:4px">${escapeHtml(child.title || "Sub-agent task")}</div>${subagentDetailHtml(detail)}</div>`;
}

/* Turn the camera on. */
export function camModal() {
  const model = currentModel();
  return `<div class="md"><b style="font-size:16px">Turn on the camera?</b><p class="mu">While the camera is on, a frame can be attached to your next question.</p><p>${
    state.t.camlocal
      ? "Only a model that runs on this machine may see a frame. Nothing leaves your computer."
      : `The frame is sent to the provider of the selected model (${escapeHtml(model?.p || "the selected model")}), which can be a cloud service.`
  }</p><div class="row"><span class="sp"></span><button class="ol" data-a="mx">Cancel</button><button class="pb" data-a="camok">Turn on</button></div></div>`;
}

/* Use the microphone.
   The app asks in its own dialog, so the question can say what is about to
   happen and where the audio goes. */
export function micModal() {
  return `<div class="md"><b style="font-size:16px">Use the microphone?</b><p class="mu">The recording is sent to the speech-to-text engine you have configured, and the transcript is put in the composer so you can edit it before you send it.</p><p>Nothing is recorded until you press Record, and the microphone is released as soon as you stop.</p><div class="row"><span class="sp"></span><button class="ol" data-a="mx">Cancel</button><button class="pb" data-a="micok">Record</button></div></div>`;
}

/* Ask for a name.
   The browser's own prompt is not used: it is a window outside the app, it
   cannot be styled, and it is not part of the reference. */
export function promptModal() {
  const ask = state.prompt;
  if (!ask) return "";
  return `<div class="md" style="width:min(420px,94vw)"><div class="row"><b style="font-size:16px">${escapeHtml(ask.title || "Name")}</b><span class="sp"></span><button data-a="mx" aria-label="Close">×</button></div>${ask.description ? `<p class="mu sm" style="margin:10px 0 0">${escapeHtml(ask.description)}</p>` : ""}<input class="in" id="pn" data-a="pn" type="${ask.type === "password" ? "password" : "text"}" style="margin-top:12px" placeholder="${escapeHtml(ask.placeholder || "Name")}" value="${escapeHtml(ask.value || "")}" /><div class="row" style="margin-top:16px"><span class="sp"></span><button class="ol" data-a="mx">Cancel</button><button class="pb" data-a="pok">${escapeHtml(ask.confirm || "Save")}</button></div></div>`;
}

/* The Slack connector.
   Two steps: the application the workspace is installed into, and the code
   Slack hands back after the person approves it. The webview cannot open a
   browser and cannot use the clipboard, so the approval link is shown in a
   field the person can select and copy themselves. */
export function slackModal() {
  const slack = state.slack || {};

  if (slack.step === "code") {
    return `<div class="md" style="width:min(520px,94vw)"><div class="row"><b style="font-size:16px">Finish the Slack connection</b><span class="sp"></span><button data-a="mx" aria-label="Close">×</button></div><p class="mu sm" style="margin:10px 0 0">Open the link below in your browser, approve the app, then paste the code Slack shows you.</p><input class="in" id="slackUrl" readonly value="${escapeHtml(slack.url || "")}" style="margin-top:12px" title="Select this link and copy it"><div class="mu sm" style="margin-top:6px">Select the link and copy it with Ctrl+C.</div><input class="in" id="slackCode" placeholder="Paste the code" style="margin-top:12px"><div class="row" style="margin-top:16px"><span class="sp"></span><button class="ol" data-a="mx">Cancel</button><button class="pb" data-a="slackcb">Connect</button></div></div>`;
  }

  const scopes = slack.scopes || [];
  const scopeRows = scopes.length
    ? scopes
        .map(
          (scope) =>
            `<div class="sr"><div style="flex:1"><b>${escapeHtml(scope.title || scope.id)}</b><div class="mu sm">${escapeHtml(scope.description || "")}</div></div><span class="mu sm">${escapeHtml(scope.id)}</span></div>`,
        )
        .join("")
    : '<div class="mu sm">The scope list could not be read.</div>';

  return `<div class="md" style="width:min(560px,94vw)"><div class="row"><b style="font-size:16px">Set up the Slack application</b><span class="sp"></span><button data-a="mx" aria-label="Close">×</button></div><p class="mu sm" style="margin:10px 0 0">Create an app at api.slack.com, give it the scopes below, then put its details here. The client secret goes to the Windows vault, never to a file the app owns.</p><div class="cd pad" style="margin-top:12px"><b>Scopes XELOXY asks for</b><div style="margin-top:6px">${scopeRows}</div></div><input class="in" id="slackId" placeholder="Client ID" style="margin-top:12px"><input class="in" id="slackSecret" type="password" placeholder="Client secret" style="margin-top:8px"><input class="in" id="slackRedirect" placeholder="Redirect URI" style="margin-top:8px" value="${escapeHtml(slack.redirect || "https://slack.com/redirect")}"><div class="row" style="margin-top:16px"><span class="sp"></span><button class="ol" data-a="mx">Cancel</button><button class="pb" data-a="slackcfg">Save</button></div></div>`;
}

/* The repair surface.
   The cache holds derived data only, so a repair or a reset never touches
   the profile. The window's own folder is in use while the app is running,
   so a reset schedules it for the next start rather than pulling it out
   from under the window. */
export function cacheModal() {
  const cache = state.cache || {};
  const job = state.cacheJob;
  const working = !!job && job.phase === "working";
  const entries = cache.entries || [];
  const rows = entries.length
    ? entries
        .map(
          (item) =>
            `<div class="sr"><span style="flex:1"><b>${escapeHtml(item.name)}</b>${item.in_use ? '<div class="mu sm">In use by the window</div>' : ""}</span><span class="mu sm">${sizeLabel(item.bytes)}</span></div>`,
        )
        .join("")
    : '<div class="mu sm">The cache is empty.</div>';

  const index = cache.memory_index;
  const indexLine = index
    ? index.stale
      ? `The memory index is out of date${index.reason ? `: ${index.reason}` : "."}`
      : `The memory index holds ${index.indexed} page(s) and is current.`
    : "";

  let progress = "";
  if (working) {
    progress = `<div class="cd pad" style="margin-top:12px"><b>${escapeHtml(job.step || "Working")}</b><div class="mu sm" style="margin-top:4px">${escapeHtml(job.message || "")}</div><div class="mu sm" style="margin-top:4px">Step ${job.done} of ${job.total}</div></div>`;
  } else if (job && job.message) {
    const title = job.phase === "done" ? "Finished" : job.phase === "cancelled" ? "Stopped" : "Could not finish";
    progress = `<div class="cd pad ${job.phase === "failed" ? "er" : ""}" style="margin-top:12px"><b>${title}</b><div class="mu sm" style="margin-top:4px">${escapeHtml(job.message)}</div></div>`;
  }

  const buttons = working
    ? '<button class="ol" data-a="cachecancel">Stop</button>'
    : '<button class="ol" data-a="cacherepair">Repair</button><button class="ol" data-a="cachereset">Reset cache</button>';

  return `<div class="md" style="width:min(520px,94vw)"><div class="row"><b style="font-size:16px">Repair and reset</b><span class="sp"></span><button data-a="mx" aria-label="Close">×</button></div><p class="mu sm" style="margin:10px 0 0">The cache holds derived data only. Your profile, your conversations and your files are never touched.</p><div class="cd pad" style="margin-top:12px"><div class="row"><b style="word-break:break-all">${escapeHtml(cache.path || "")}</b><span class="sp"></span><span class="mu sm">${sizeLabel(cache.bytes)}</span></div><div style="margin-top:8px">${rows}</div>${indexLine ? `<div class="mu sm" style="margin-top:8px">${escapeHtml(indexLine)}</div>` : ""}</div>${progress}<div class="row" style="margin-top:16px"><span class="sp"></span>${buttons}<button class="pb" data-a="mx">Done</button></div></div>`;
}

/* The model shortcut picker.
   Two steps: the model that gets the key, then the key itself. The keys are
   the ones the backend accepts, so the sheet cannot offer a key that would
   be refused. */
export function shortcutModal() {
  const pick = state.shortcut || {};
  const keys = ["ctrl+1", "ctrl+2", "ctrl+3", "ctrl+4", "ctrl+5", "ctrl+6", "ctrl+7", "ctrl+8", "ctrl+9"];

  if (pick.step === "key") {
    const model = state.models.find((item) => item.id === pick.model);
    const name = model ? model.n : "this model";
    const current = state.shortcuts[pick.model] || "";
    /* A key belongs to one model, so a key that another model holds is
       shown as taken rather than offered. */
    const takenBy = (key) => {
      const owner = Object.entries(state.shortcuts).find(([id, value]) => value === key && id !== pick.model);
      return owner ? state.models.find((item) => item.id === owner[0])?.n || owner[0] : "";
    };
    const grid = keys
      .map((key) => {
        const owner = takenBy(key);
        const mine = key === current;
        const disabled = owner ? "disabled" : "";
        const note = owner ? `Used by ${owner}` : mine ? "This model's key" : "";
        return `<button class="kb" data-a="shortcutkey" data-v="${key}" ${disabled} title="${escapeHtml(note)}" style="${mine ? "border-color:var(--ac)" : ""}">${escapeHtml(shortcutLabel(key))}</button>`;
      })
      .join("");
    return `<div class="md" style="width:min(460px,94vw)"><div class="row"><button class="ol" data-a="shortcutback">Back</button><b style="font-size:16px">Shortcut for ${escapeHtml(name)}</b><span class="sp"></span><button data-a="mx" aria-label="Close">×</button></div><p class="mu sm" style="margin:10px 0 0">Press Ctrl and a number from 1 to 9 to switch to this model.</p><div class="row" style="flex-wrap:wrap;margin-top:14px">${grid}</div>${current ? `<div class="row" style="margin-top:16px"><span class="mu sm">This model answers to ${escapeHtml(shortcutLabel(current))}.</span><span class="sp"></span><button class="ol" data-a="shortcutclear">Remove shortcut</button></div>` : ""}<div class="row" style="margin-top:16px"><span class="sp"></span><button class="ol" data-a="mx">Cancel</button><button class="pb" data-a="mx">Done</button></div></div>`;
  }

  const query = (state.shortcutQ || "").toLowerCase();
  const found = state.models.filter((item) => `${item.n}${item.p}`.toLowerCase().includes(query));
  const rows = found.length
    ? found
        .map(
          (model) =>
            `<div class="sr"><span style="flex:1"><b>${escapeHtml(model.n)}</b><div class="mu sm">${escapeHtml(model.p || "")}</div></span>${state.shortcuts[model.id] ? `<span class="kb">${escapeHtml(shortcutLabel(state.shortcuts[model.id]))}</span>` : ""}<button class="ol" data-a="shortcutmodel" data-v="${escapeHtml(model.id)}">Choose</button></div>`,
        )
        .join("")
    : '<div class="mu sm">No model matches that.</div>';

  return `<div class="md" style="width:min(520px,94vw)"><div class="row"><b style="font-size:16px">Add a model shortcut</b><span class="sp"></span><button data-a="mx" aria-label="Close">×</button></div><p class="mu sm" style="margin:10px 0 0">Choose the model the key should answer to.</p><input class="in" style="margin:12px 0" data-a="shortcutq" placeholder="Search models…" value="${escapeHtml(state.shortcutQ || "")}"><div style="max-height:300px;overflow:auto">${rows}</div><div class="row" style="margin-top:16px"><span class="sp"></span><button class="ol" data-a="mx">Cancel</button></div></div>`;
}

/* The password sheet.
   A password that is already set can only be changed by giving the one
   that is set now. The password is never shown again, so it cannot be
   recovered from the app. */
export function passwordModal() {
  const hasPassword = !!state.profile?.has_password;
  return `<div class="md" style="width:min(420px,94vw)"><div class="row"><b style="font-size:16px">${hasPassword ? "Change the password" : "Set a password"}</b><span class="sp"></span><button data-a="mx" aria-label="Close">×</button></div><p class="mu sm" style="margin:10px 0 0">The password is checked on this device and kept in the Windows vault. It is not a secret that can be recovered, so keep a note of it somewhere safe.</p>${hasPassword ? '<input class="in" id="pwCurrent" type="password" placeholder="The password that is set now" style="margin-top:12px" autocomplete="current-password">' : ""}<input class="in" id="pwNew" type="password" placeholder="The new password" style="margin-top:${hasPassword ? "8px" : "12px"}" autocomplete="new-password"><div class="row" style="margin-top:16px"><span class="sp"></span><button class="ol" data-a="mx">Cancel</button><button class="pb" data-a="passwordsave">Save</button></div></div>`;
}

/* The profiles on this machine.
   The backend knows which folders are profiles, so the list is the one it
   gives. Switching starts XELOXY again on the profile that was chosen. */
export function profilesModal() {
  const profiles = state.profiles || [];
  const rows = profiles.length
    ? profiles
        .map(
          (profile) =>
            `<div class="sr"><span style="flex:1"><b>${escapeHtml(profile.name)}</b><div class="mu sm">${escapeHtml(profile.path)}</div></span>${profile.active ? '<span class="mu sm">In use</span>' : `<button class="ol" data-a="profileswitch" data-v="${escapeHtml(profile.path)}">Switch</button>`}</div>`,
        )
        .join("")
    : '<div class="mu sm">No profile was found on this machine.</div>';
  return `<div class="md" style="width:min(520px,94vw)"><div class="row"><b style="font-size:16px">Profiles</b><span class="sp"></span><button data-a="mx" aria-label="Close">×</button></div><p class="mu sm" style="margin:10px 0 0">Each profile has its own data folder. Switching starts XELOXY again on the profile you choose.</p><div style="max-height:280px;overflow:auto;margin-top:12px">${rows}</div><div class="row" style="margin-top:16px"><input class="in" id="newProfileName" placeholder="Name for a new profile" style="flex:1"><button class="ol" data-a="profilenew">New profile</button><span class="sp"></span><button class="pb" data-a="mx">Done</button></div></div>`;
}

/* The removal sheet.
   The profile cannot be removed while the app is using it, so the request
   is left for the next start. The name has to be typed back, so a stray
   click cannot remove anything. */
export function deleteProfileModal() {
  const name = state.profileName || "Local profile";
  return `<div class="md" style="width:min(440px,94vw)"><div class="row"><b style="font-size:16px">Delete this profile?</b><span class="sp"></span><button data-a="mx" aria-label="Close">×</button></div><p class="mu sm" style="margin:10px 0 0">${escapeHtml(name)} and everything in it are removed the next time XELOXY starts. Export it first if you want to keep it.</p><input class="in" id="deleteConfirm" placeholder="Type ${escapeHtml(name)} to confirm" style="margin-top:12px"><div class="row" style="margin-top:16px"><span class="sp"></span><button class="ol" data-a="mx">Cancel</button><button class="ol er" data-a="deleteprofileconfirm">Delete</button></div></div>`;
}

/* The export sheet.
   The webview cannot use the clipboard, so the path is shown in a field
   the person can select and copy themselves. */
export function exportModal() {
  const report = state.profileExport || {};
  return `<div class="md" style="width:min(520px,94vw)"><div class="row"><b style="font-size:16px">The profile was exported</b><span class="sp"></span><button data-a="mx" aria-label="Close">×</button></div><p class="mu sm" style="margin:10px 0 0">${report.files ?? 0} file(s) were written. Select the path and copy it with Ctrl+C.</p><input class="in" id="exportPath" readonly value="${escapeHtml(report.path || "")}" style="margin-top:12px" title="Select this path and copy it"><div class="mu sm" style="margin-top:6px">The file is a ZIP. Anything that opens a ZIP can read it.</div><div class="row" style="margin-top:16px"><span class="sp"></span><button class="pb" data-a="mx">Done</button></div></div>`;
}

/* The permissions editor for one MCP server.
   The permissions and the network policies come from the backend, so the
   editor can only offer what the backend actually understands. */
export function mcpPermModal() {
  const edit = state.mcpEdit;
  if (!edit) return "";
  const server = state.mcp.find((item) => item.id === edit.id);
  const name = server ? server.n : "this server";
  const permissions = state.mcpPerms.permissions || [];
  const policies = state.mcpPerms.network_policies || [];
  const chosen = edit.permissions || [];
  return `<div class="md" style="width:min(520px,94vw)"><div class="row"><b style="font-size:16px">Permissions for ${escapeHtml(name)}</b><span class="sp"></span><button data-a="mx" aria-label="Close">×</button></div><p class="mu sm" style="margin:8px 0 0">Every call still asks first. These are the things the server is allowed to ask for at all.</p><div style="margin-top:14px">${permissions
    .map(
      (permission) =>
        `<label class="sr" style="cursor:pointer"><span style="flex:1"><b>${escapeHtml(permission.label)}</b><div class="mu sm">${escapeHtml(permission.id)}</div></span><input type="checkbox" data-a="mcpperm" data-v="${escapeHtml(permission.id)}" ${chosen.includes(permission.id) ? "checked" : ""}></label>`,
    )
    .join("")}</div><div class="mu sm" style="margin:16px 0 6px">Network</div><div class="row" style="flex-wrap:wrap">${policies
    .map(
      (policy) =>
        `<button class="chip" data-a="mcpnet" data-v="${escapeHtml(policy.id)}" style="${edit.networkPolicy === policy.id ? "background:var(--hv)" : ""}">${escapeHtml(policy.label)}</button>`,
    )
    .join("")}</div><input class="in" id="mcpOrigins" data-a="mcpOrigins" style="margin-top:10px" placeholder="Allowed origins, one per line" value="${escapeHtml(edit.originsText ?? (edit.origins || []).join("\n"))}"><p class="mu sm" style="margin:8px 0 0">Only used when the network is set to the listed origins.</p><div class="row" style="margin-top:16px"><span class="sp"></span><button class="ol" data-a="mx">Cancel</button><button class="pb" data-a="mcpsave">Save</button></div></div>`;
}
