# XELOXY queue status

One row per queue item, so the state of the work is readable without
reading the whole master to-do. Items 0 to 5 are the continuation queue
in `docs/MASTER_TODO.md`; items 6 to 13 are the open items recorded on
2026-11-18. Evidence for every claim lives in `BUILD_STATUS.md` and
`docs/UI_DECISIONS.md`.

Last updated: 2026-11-18.

| # | Item | Status | Notes |
|---|---|---|---|
| 0 | Housekeeping | DONE | Section-15 work committed with `docs/SIDECAR_ISOLATION.md`. The temporary sidecar password file on C: was deleted. The whole-history secret scan found one NVIDIA-shaped fixture in `crates/xeloxy-security/src/redact.rs`, replaced forward with a synthetic value; scrubbing the history is item 9. |
| 1 | Camera privacy and consent | DONE | Committed as `fba1424`. The consent names the provider and says whether the frames stay on this machine. The grant is per session and can be withdrawn. A frame is never written to disk, to a log or to the repository. |
| 2 | UI audit and crawler sprint | DONE | `tools/ui-crawl/crawl.js` walks every screen and reports the controls that do nothing, the ones with no accessible name and the disabled ones with no readable reason. The run of 2026-11-18 covered 14 screens and found nothing wrong. |
| 3 | Sidecar model resolution | DONE | The sidecar is the OpenCode V2 engine and only V2. The live run answers on `nvidia/nemotron-3.5-lightning-30b-a3b` with `prompt_transport "v2"`. |
| 4 | Profile hardening | DONE | The sidecar owns its data, configuration, cache, state and home directory inside the XELOXY profile. The live sidecar's log watches no path outside the profile. |
| 5 | WP-C to WP-I | IN PROGRESS | WP-C is done. WP-D has two slices: the file explorer over bound folders (routes `/api/workspace/tree` and `/api/workspace/file`), and the 2026-11-18 pass that trimmed the conversation row menu, made drafts save and clear when their conversation is left, and raised the chat answer cap to 300 seconds. The editor, the diff view, the terminal, the Git panel, the task timeline and the approvals inbox are still to come. WP-E to WP-I are open. |
| 6 | P1: UI exactness from the reference | OPEN | The reference is law and overrides earlier UI specs. The two attachments provided so far are byte-identical, so the readings taken from them hold; the person says an updated reference is coming, and the exactness pass waits for it. The known deviations to reconcile are listed in `docs/UI_DECISIONS.md` and the master to-do. |
| 7 | P2: make the reference UI functional | OPEN | Follows P1. Every control works, is visibly disabled with a reason, or is hidden. |
| 8 | HAL hardening | OPEN | The `/api/hal` handler runs blocking `Command::output()` calls (nvidia-smi, `ollama ps`) on the async runtime, and a hang in one of them froze the whole server on 2026-11-18. The fix is `tokio::task::spawn_blocking` for `cached_profile()` and timeouts on the blocking calls. Not blocking: a fresh process served `/api/hal` in 858 ms and the freeze did not reproduce. |
| 9 | History scrub decision | NEEDS USER | The NVIDIA-key-shaped fixture in `crates/xeloxy-security/src/redact.rs` has been in the git history since `af3f7806`. It is fixed forward; rewriting the history is irreversible and is the person's call. Rotation advice applies if that key could ever have been live. |
| 10 | Skills section | NEEDS USER | A dedicated Skills section goes in the left sidebar and in the Settings UI, but the person will supply the instruction and an updated reference. Do not invent the placement. |
| 11 | Updated reference HTML | NEEDS USER | The person said an updated `XELOXY_UI_REFERENCE.html` is coming. P1 starts from it. |
| 12 | Effort as an OpenCode variant | OPEN | The effort is recorded in the run binding but the OpenCode path cannot pass it to the provider call. Proving it needs `GET /api/model` variants on the live sidecar and a usage-evidence prompt. Until then the chip's notice stays. |
| 13 | The intermittent silent exit | OPEN | `xeloxy-desktop` was observed once to exit silently with no log line. One occurrence, no reproduction; a separate look when the gate is quiet. |
