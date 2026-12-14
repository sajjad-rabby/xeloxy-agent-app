# XELOXY DATA HONESTY AUDIT

Every surface in the shell is traced to the endpoint it reads, and to what it
shows when there is no data. The rule the app follows: a surface never shows
something that is not there. Either it shows the real value, or it shows an
empty state that says so, or it is hidden.

Date: 2026-11-12. Verified against the live app on the throwaway profile
`E:\XELOXY-Rust\profile-wpc` and against the source.

> The throwaway profiles moved on 2026-11-27; they are now under
> `E:\Xeloxy Agent APP\.local\profiles\`. See
> [`DEVELOPMENT_LAYOUT.md`](DEVELOPMENT_LAYOUT.md).

## The surfaces

| Surface | Where it is | Endpoint it reads | With no data |
|---|---|---|---|
| Recent | The sidebar, under the Recent heading | `GET /api/sessions` | The list is replaced by the line "No conversations yet". The dashboard shows "No conversations yet." |
| Projects | The sidebar, under the Workspaces heading | `GET /api/sessions` (the folders the conversations are bound to) and `GET /api/settings` (the named workspace registry) | The sidebar shows nothing under the heading. The Projects screen shows "No folder is bound yet. Every conversation lives in the profile folder until it is bound to one." |
| Pinned | The sidebar, under the Pinned heading | `GET /api/sessions`, the `pinned` flag on each conversation | The whole Pinned group is **hidden**, not an empty row. The store has no pin flag yet, so there is nothing to show. |
| The profile footer | The bottom of the sidebar | `GET /api/profile` | The name reads "Local profile" and the second line reads "Set up a local profile" until the person names the profile. The initials read "LO" until then. |
| The Tasks badge | The top bar, on the Tasks button | `GET /api/approvals`, the `count` | The badge is **hidden**. The button is still there, and opens the activity drawer, which says "Nothing has happened yet." |
| The status bar | A dense desktop shell usually has no bottom status bar | The information moved into the status chip's details panel: `GET /api/status` for the engine, the state, the version, the transport, the provider count, the voice, the memory and the python flags; `GET /api/profile` for the profile name | There is no empty state to reach, because the panel lists facts rather than a value: "Provider 0 of 94 connected", "Profile this machine", and the rest. |

## What each surface is not allowed to do

- The Recent list may not repeat the project label before every conversation.
  The workspace is named once, in the Workspaces group above it, and the
  conversations sit under it.
- The Pinned group may not appear with nothing in it.
- The Tasks badge may not show a zero.
- The profile footer may not claim a cloud account, a sync or a signed-in
  state. It is a local profile, and it says "Local profile".
- The status chip may not claim the engine is ready when the readiness
  ladder says otherwise. It carries the engine's own label, not a summary
  of it.

## The engine state in the status chip

The chip reads `<engine> · <state>`, for example "OpenCode · Model ready".
The engine name is the engine that answered, not the engine that was asked
for: with the choice set to Auto, the name comes from the running sidecar's
own binary. The details panel behind it lists the engine, the state, the
version, the model that was chosen, the model that actually answered, the
transport, the reason, the provider count, the profile, the voice, the
memory and the python flag, each from the same payload.

## How this is checked

`tools/ui-smoke/smoke.js` runs against the live app and asserts the parts
that can be asserted mechanically: the navigation carries only the screens
that work, the profile footer says it is local, the status chip names the
engine and its state, and every screen renders real content or an empty
state that says so. The run before this document was written was **58/58**.

The empty states themselves were checked against a fresh profile, where the
first-run gate asks for the name and the password before anything else is
shown.
