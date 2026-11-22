/* The profile gate.

   The backend keeps the local profile behind a password. The reference
   prototype has no lock screen, so this one is drawn in the same visual
   language but it is not part of the reference: it only appears when a
   password is actually set, and the app behind it is not drawn until the
   person signs in. */

import { api } from "./api.js";
import { escapeHtml } from "./dom.js";

/* The sign-in screen. */
export function signInScreen(error) {
  return `<div class="ov" style="background:var(--bg)"><div class="md" style="width:min(380px,92vw)">
<div class="row"><span class="logo">X</span><div><b>XELOXY</b><div class="mu sm">This profile is locked</div></div></div>
<form id="gate-form" style="margin-top:18px">
  <input class="in" id="gate-password" type="password" placeholder="Password" autocomplete="current-password" autofocus />
  ${error ? `<div class="er sm" style="margin-top:8px">${escapeHtml(error)}</div>` : ""}
  <div class="row" style="margin-top:14px;justify-content:flex-end"><button class="pb" type="submit">Sign in</button></div>
</form>
<p class="mu sm" style="margin:16px 0 0">The password is checked on this device. Nothing is sent anywhere.</p>
</div></div>`;
}

/* The first-run screen: the profile needs a name before it can be used. */
export function setupScreen(error) {
  return `<div class="ov" style="background:var(--bg)"><div class="md" style="width:min(380px,92vw)">
<div class="row"><span class="logo">X</span><div><b>Set up this profile</b><div class="mu sm">Everything stays on this device</div></div></div>
<form id="gate-form" style="margin-top:18px">
  <input class="in" id="gate-name" placeholder="Your name" autocomplete="name" autofocus />
  <input class="in" id="gate-password" type="password" placeholder="Password (optional)" autocomplete="new-password" style="margin-top:10px" />
  ${error ? `<div class="er sm" style="margin-top:8px">${escapeHtml(error)}</div>` : ""}
  <div class="row" style="margin-top:14px;justify-content:flex-end"><button class="pb" type="submit">Continue</button></div>
</form>
</div></div>`;
}

/* Sign in with the password. */
export async function signIn(password) {
  return api("/api/profile/signin", { method: "POST", body: { password } });
}

/* Set the profile up. */
export async function setupProfile(name, password) {
  return api("/api/profile", { method: "POST", body: { name, password } });
}

/* Read the profile. */
export async function readProfile() {
  const result = await api("/api/profile");
  return result?.profile || null;
}
