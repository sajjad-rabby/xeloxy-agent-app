# XELOXY C: CLEANUP LIST

The exact list of what XELOXY leaves on the C: drive, and what happens to it.
Nothing on this list is removed until the replacement install has passed its
smoke tests. The list is written first so the approval is about named items,
not a vague promise.

Date: 2026-11-12. Verified against the live machine with `cmdkey /list` and a
directory survey of `%LOCALAPPDATA%`, `%APPDATA%` and the temporary folder.

> A record of 2026-11-12. The `E:\XELOXY-Rust\app` and
> `E:\XELOXY-Rust\profile` paths it names moved on 2026-11-27: the program
> folder is now `%LOCALAPPDATA%\Programs\XELOXY` and the profile folder is
> `%LOCALAPPDATA%\XELOXY`, with the cache at `%LOCALAPPDATA%\XELOXY-cache`.
> See [`DEVELOPMENT_LAYOUT.md`](DEVELOPMENT_LAYOUT.md).

## The rule

The working rule is that XELOXY keeps its data on E: and writes nothing new to
C:. The app's profile, its cache, its WebView2 data and its logs all live under
one root on E:. The installer writes `profile-path.txt` next to the program, so
an installed copy always opens the profile it was installed with.

## What is on C: now

| Item | Where | Who made it | What happens |
|---|---|---|---|
| The temporary harnesses | `C:\Users\Sajjad\AppData\Local\Temp\opencode\` — 140 files, 737 MB | The agent, while building and checking the app | **Removed.** They are the capture scripts, the CDP probes and the parity composition scripts. Nothing in the app reads them. |
| The Credential Manager test entries | 7 entries under the `XELOXY-TEST` and `XELOXY-test` prefixes | The test suite, before the cleanup fix | **Already removed.** The test that wrote them now takes the vault guard, uses a random name and deletes what it made. A test run after the fix leaves nothing behind. |
| The OpenCode sidecar | under another agent application's Program directory | Another installed agent application, not XELOXY | **Kept.** It belongs to another installed agent application. WP-H ships XELOXY's own copy on E:, and after that the app stops reading this path. It is not XELOXY's to delete. |
| The dev fallback profile | `%APPDATA%\xeloxy\` | XELOXY, only when it runs with no `XELOXY_HOME` and no installed profile pointer | **Does not exist now.** If a dev run creates it, it is removed by this cleanup. The installed app never creates it, because the installer writes the profile pointer on E:. |
| The WebView2 data | `%LOCALAPPDATA%\<app>\EBWebView` | XELOXY, if the data directory is left at the default | **Does not exist now.** The shell sets the data directory to `<profile parent>\cache\webview2`, which is on E:. The cleanup checks for it and removes it if a run left one behind. |

## What is kept, and why

Three Credential Manager entries are real and stay:

| Entry | What it is |
|---|---|
| `XELOXY/opencode.server.password` | The password for the supervised OpenCode sidecar. |
| `XELOXY/profile/local-password` | The local profile's sign-in password. |
| `XELOXY/provider/NVIDIA_API_KEY` | The NVIDIA provider key. |

Nothing else in the Credential Manager is touched. The entries that belong to
Windows, GitHub, Docker, Adobe, NordVPN, Xbox and the mail accounts are not
XELOXY's and are never listed for removal.

## The order

1. The replacement is installed to `E:\XELOXY-Rust\app` with its profile on
   E:.
2. The smoke tests run against the installed copy and pass.
3. The items above are removed, and the removal is recorded in
   `BUILD_STATUS.md` with the before and after counts.
4. If the smoke tests fail, nothing is removed. The old install stays.

## The state of the approval

The person approved the C: cleanup on 2026-11-12. The approval covers the list
above. The removal itself waits for step 2, because removing the old install
before the new one is known to work would leave the machine with neither.

The seven Credential Manager test entries were removed on 2026-11-12, after a
test run confirmed that the fixed test leaves nothing behind. The three real
entries were checked and left in place.

## The plan as it stands on 2026-11-23

The plan was reviewed again after the final release gate. It is prepared but
it has not been executed. The newer directive says the cleanup must not be
run, so a fresh explicit approval is needed before any item below is touched.
The approval recorded above is not treated as permission to proceed now.

The scope is unchanged and is limited to these items:

- The temporary harnesses under `C:\Users\Sajjad\AppData\Local\Temp\opencode\`.
  These are agent build and capture scripts, not application files. They are
  still in use by the current work and must not be removed while it runs.
- The seven Credential Manager test entries, which were already removed on
  2026-11-12. Nothing remains to do for them.
- The dev fallback profile at `%APPDATA%\xeloxy\`, if one exists. It does not
  exist now.
- The WebView2 data at `%LOCALAPPDATA%\<app>\EBWebView`, if one exists. It
  does not exist now, because the shell points WebView2 at the E: profile.

What is kept is unchanged: the OpenCode sidecar installed by another application, every credential that does
not belong to a removed test, and all unrelated applications and tools.

One detail in the table above is now out of date. The entry
`XELOXY/profile/local-password` was removed during the release work and no
longer exists. The remaining real entries are the sidecar password, the
rotated NVIDIA key and the connector tokens. No credential is removed by this
plan.

The order is unchanged. The replacement install has to pass its smoke tests
first, then the named items are removed and the before and after counts are
recorded here. If the smoke tests fail, nothing is removed.

## The cleanup was executed on 2026-11-24

The person gave explicit approval to execute the cleanup after the new setup
had passed its isolated tests and the old production install had been removed.
The before and after counts are:

| Item | Before | After |
| --- | --- | --- |
| Temporary harnesses under `C:\Users\Sajjad\AppData\Local\Temp\opencode\` | 769 files, 316,534,568 bytes | 0 files, folder gone |
| Dev fallback profile at `%APPDATA%\xeloxy\` | 16 files | 0 files, folder gone |
| WebView2 data at `%LOCALAPPDATA%\XELOXY\EBWebView` | not present | not present |
| Credential Manager test entries | 0 | 0 |

The dev fallback profile turned out to exist after all, despite the earlier
survey. It held only empty databases, the two bundled skills and a default
configuration with no engine path. It was a dev-run artifact and was removed
under the approved item.

What was checked afterwards: the OpenCode sidecar installed by another application is still present, the six
real credential entries are untouched, the production profile at
`E:\XELOXY-Rust\profile` still holds its 22 files, the backup at
`E:\XELOXY-Rust\backups\profile-20261124-015754` still holds its 23 files, and
no XELOXY application or engine process is running.

Nothing outside the approved list was removed.
