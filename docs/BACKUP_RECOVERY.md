# Backup and recovery record

## Recovery point before the clean frontend rebuild (2026-11-19)

| Item | Value |
| --- | --- |
| Backup path | `E:\XELOXY-Rust\backups\xeloxy-app-pre-rebuild-20261119\repo` |
| Branch | `wip/phase0-2026-11-07` |
| HEAD at backup time | `afcd872` ("WP-D: smoke fixes, the row menu trim, draft-on-leave and the 300 s answer cap") |
| Working tree at backup time | 12 modified files + 18 untracked files (HAL hang fix, P1 UI WIP, crawler/smoke edits, docs) — all captured |
| Copy method | `robocopy /E /XD target` — 30,680 files, 1.368 GB, 0 failed |
| Verification | `git log` HEAD matches; `git status --porcelain` entry count matches (30); `git fsck` clean (dangling blobs only) |
| Excluded | `target/` build artifacts only (rebuildable with `cargo build`) |

## What the backup contains

- Full git history (all commits up to and including `afcd872`).
- The uncommitted HAL hang fix: `crates/xeloxy-hal/src/proc.rs` (new), `ollama.rs`, `gpu.rs`, `lib.rs`, `crates/xeloxy-ui/src/lib.rs`.
- The uncommitted P1 UI WIP: `app.js`, `index.html`, `styles.css`, `smoke.js`, `crawl.js`, `settings_api.rs`, `docs/UI_DECISIONS.md`, `docs/UI_SPEC.md`.
- Untracked leftovers: `app-err.txt`, `app-out.txt`, `docs/issues/*.png`.
- The `research/` and `.research_cache/` reference material (1.1 GB) — copied as-is.

## How to recover

1. Full restore: copy `E:\XELOXY-Rust\backups\xeloxy-app-pre-rebuild-20261119\repo` back over `E:\Xeloxy Agent APP` (or to a new location), then `cargo build` to regenerate `target/`.
2. History only: `git clone E:\XELOXY-Rust\backups\xeloxy-app-pre-rebuild-20261119\repo <dest>` — the clone carries the full commit history; uncommitted work must come from the file copy.
3. Single files: the backup tree is browsable; every file is a plain copy.

## Rules honored

- Backup and all work stay on `E:` only. Nothing written to `D:\Xeloxy`, `E:\Xeloxy`, or `C:`.
- No history rewrite, no force push, no reset — the original repository and its history are preserved untouched.
