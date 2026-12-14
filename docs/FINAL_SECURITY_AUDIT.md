# The final security audit

Audit date: 22 November 2026. Target: the Rust workspace at `E:\Xeloxy Agent APP`,
branch `wip/phase0-2026-11-07`.

This document is the outcome of the security review that the release directive
asks for. Three read-only reviews were run against the repository on 22
November 2026. They found sixty-three findings between them. The pre-release
cleanup found one more, which is recorded here as well. Every one of them is
listed below with its severity and what was done about it.

The three source reports are kept outside the repository, in
`E:\XeloxyGameFactory\reports\`, so that the findings can be read in full
without being mistaken for work that is already done:

- `xeloxy-agent-app-security-audit-2026-11-22.md`, the Rust core review.
- `xeloxy-webview-desktop-audit.md`, the webview, desktop shell, sidecar and
  Rig review.
- `xeloxy-skills-mcp-deps-audit.md`, the skills, MCP, connector, dependency
  and code quality review.

## 1. Method and limits

The three reviews were read-only. They read source and ran targeted searches;
they did not build, test or send a live request, because the release binary
was locked by a running instance of the app at the time. Every finding
therefore describes the code as it was written at commit `4416f9b`.

The work that followed was done in eleven batches, each one committed with its
own tests. The gates that were run after each batch are listed in section 9.
The findings below are classified against the code as it stands now, not
against the code the reviews read.

Three limits are worth stating plainly, because they bound what this document
can claim.

- The OpenCode V2 sidecar is a separate program. Its own handling of skill
  frontmatter, of the permission rules in `opencode.json`, of its loopback
  checks and of its password was not read from this repository. Where a
  finding depends on the sidecar's behaviour, the outcome says so.
- The `xeloxy-workspace`, `xeloxy-memory` and `xeloxy-py` crates were outside
  the scope of the reviews. They are reachable from the API surface and
  deserve their own pass before the release.
- The reviews were static. The live gates in section 9 are what turned the
  code changes into evidence.

## 2. How to read the outcomes

Every finding carries one of four outcomes.

- **Fixed and tested.** The behaviour the finding described no longer exists,
  and a regression test covers it.
- **Mitigated with evidence.** The behaviour still exists, but the path that
  reached it is closed by another control, and the evidence for that is named.
- **Accepted with documented reasoning.** The behaviour is deliberate. The
  reason it is safe to keep is written down in section 6.
- **Blocked.** The finding cannot be closed in this repository. What it waits
  for, and what happens in the meantime, is written down in section 7. No
  finding carries this outcome now.

## 3. The summary

| Source | Findings | Critical | High | Medium | Low | Informational |
| --- | --- | --- | --- | --- | --- | --- |
| Rust core | 12 | 0 | 0 | 3 | 8 | 1 |
| Webview, desktop, sidecar, Rig | 23 | 0 | 1 | 6 | 7 | 9 |
| Skills, MCP, connectors, dependencies | 28 | 0 | 9 | 6 | 10 | 3 |
| Pre-release cleanup and release work | 5 | 0 | 0 | 4 | 1 | 0 |
| **Total** | **68** | **0** | **10** | **19** | **26** | **13** |

| Outcome | Count |
| --- | --- |
| Fixed and tested | 51 |
| Mitigated with evidence | 3 |
| Accepted with documented reasoning | 14 |
| Blocked | 0 |

**The release gate.** No Critical finding is open. No High finding is open.
Every High finding in the three reviews was closed and tested. The one
finding that was still open, a Medium, was closed by the Stage D release
work and is described in section 8. No finding is blocked.

## 4. The Rust core review

| ID | Severity | Finding | Outcome | What was done |
| --- | --- | --- | --- | --- |
| AUD-01 | Medium | An "always" approval was keyed to the profile rather than to the workspace, so a grant given in one folder applied to every folder bound to that profile | Fixed and tested | The chat request carries the workspace, the Rig hook and the OpenCode poller use it as the project key, and the poller watches every configured workspace rather than the profile root alone |
| AUD-02 | Medium | Skill frontmatter was written as raw text, so a newline in a name could add a key of its own, and the skill permission model was never enforced | Fixed and tested | The frontmatter values are written as quoted YAML scalars, and a skill has to be switched on, reviewed or approved, in scope and free of a refused permission before it is used. The rule lives in one place, `xeloxy_mcp::skills::ensure_skill_allowed`, and the interface calls it |
| AUD-03 | Medium | The only path that runs an MCP tool had no approval gate in it | Fixed and tested | The gate now sits inside `call_tool_in_turn`, before the turn is claimed, so every path to the supervisor passes through it. With no gate connected the call is refused rather than run |
| AUD-04 | Low | A server that declared the filesystem permission mapped to a write capability that the default policy already allowed | Fixed and tested | The capability is taken from the permissions the server declares, the strongest one wins, and a capability that reaches outside the workspace is always put to the person even when the policy would allow it |
| AUD-05 | Low | The `Origin` header was compared with the `Host` header by prefix, so `http://127.0.0.1.attacker.example` was accepted | Fixed and tested | The comparison is exact, on scheme, host and port, and understands a bracketed IPv6 host. `a_foreign_origin_is_refused` and `an_origin_on_another_port_is_refused` cover it |
| AUD-06 | Low | The toast and the error line on the sign-in and setup screens put text into the page unescaped | Fixed and tested | Both go through the escape helper the rest of the page uses |
| AUD-07 | Low | The sidecar password came from a generator that is not cryptographic | Fixed and tested | The password is drawn from the operating system's random source, with rejection sampling, and the generator answers with an error rather than falling back to a weaker one |
| AUD-08 | Low | A vault read left the credential blob allocated when the stored bytes were not valid UTF-8 | Fixed and tested | The blob is freed before the error is returned |
| AUD-09 | Low | A marker file inside the profile caused the whole profile to be deleted on the next launch | Fixed and tested | The marker now sits beside the profile rather than inside it, it has to name the profile that is about to be removed, and a marker that names another profile removes nothing |
| AUD-10 | Low | Temporary files had predictable names, including a script that was written and then run | Fixed and tested | The names are drawn from the random source instead of the clock and a counter |
| AUD-11 | Informational | The profile export carries the conversation database, the audit log and the vault name index | Accepted with documented reasoning | See section 6 |
| AUD-12 | Low | The generated sidecar configuration had no rule for the MCP tool actions | Fixed and tested | The configuration asks before an MCP tool runs, and the one built-in action that is not an MCP tool keeps the answer it had. `the_sidecar_asks_before_it_uses_an_mcp_tool` covers it |

## 5. The webview, desktop shell, sidecar and Rig review

| ID | Severity | Finding | Outcome | What was done |
| --- | --- | --- | --- | --- |
| A1 | High | The MCP sign-in page put the server's own words into the page without escaping them, so a script in an error message ran in the person's browser at the app's own origin | Fixed and tested | The title and the message are escaped, the page carries its own content security policy, and the sign-in page no longer reflects the provider's text as markup |
| A2 | Medium | The `Origin` header was compared by prefix, so a lookalike origin was accepted | Fixed and tested | The comparison is exact. See AUD-05 |
| A3 | Medium | Fifteen write routes carry no body, so a browser could reach them with a simple cross-site POST | Mitigated with evidence | The exact origin check closes the path. A browser sends an `Origin` header on every cross-site POST, including a simple one, and the check now refuses anything that is not the app's own origin. The routes still take no body, so a process running as the same user can call them, which is inside the accepted boundary in section 6 |
| A4 | Low | The CLI serves on a fixed port and the desktop port can be learned | Accepted with documented reasoning | See section 6 |
| A5 | Medium | Removing the profile password asked for nothing | Fixed and tested | It asks for the current password and answers 401 when it is wrong |
| A6 | Medium | Neither shell sent a content security policy | Fixed and tested | The policy is sent on every response, and the page that is shown after an OAuth round trip keeps a stricter one of its own. `the_security_headers_are_on_the_page` covers it |
| A7 | Low | Three DOM sinks rendered text without escaping | Fixed and tested | The toast, the gate error and the Kiri status line go through the escape helper |
| A8 | Low | The desktop webview had no navigation guard | Fixed and tested | The webview may only navigate to the app's own origin |
| A9 | Informational | The local API has no authentication and registers 138 routes | Accepted with documented reasoning | See section 6 |
| A10 | Low | The fallback service served a folder relative to the working directory | Fixed and tested | An unknown path answers 404 instead of serving a file from the working directory |
| A11 | Informational | The development interface switch stayed in the release build and pointed at an absolute path on the build machine | Fixed and tested | The switch is compiled out of release builds. The sample data switch is separate and is off unless it is deliberately turned on |
| B1 | Medium | The sidecar binary was taken from `PATH` and executed before it was validated | Fixed and tested | The release ships its own OpenCode V2 build and the installer names it in the profile configuration, and an explicit path is the first thing the resolver looks at. See section 8 |
| B2 | Low | The sidecar password came from a generator that is not cryptographic | Fixed and tested | See AUD-07 |
| B3 | Low | The sidecar password travels in the child environment and in Basic-auth headers | Accepted with documented reasoning | See section 6 |
| B4 | Informational | The sidecar binds loopback only and its hostname cannot be changed | Accepted with documented reasoning | Clean as the review found it. The hostname is not reachable from any settings route, and it stays that way |
| B5 | Informational | Provider keys never reach the disk | Accepted with documented reasoning | Clean as the review found it. The generated configuration refers to the keys by the name of an environment variable |
| B6 | Informational | The sidecar runs with an isolated environment inside the profile | Accepted with documented reasoning | Clean as the review found it |
| B7 | Informational | Restart coalescing, the lifecycle lock and child reaping are correct | Accepted with documented reasoning | Clean as the review found it |
| B8 | Informational | The engine port can move and is reported on an unauthenticated endpoint | Accepted with documented reasoning | See section 6 |
| B9 | Low | The generated sidecar configuration had no rule for the MCP tool actions | Fixed and tested | See AUD-12 |
| C1 | Informational | The Rig permission hook is fail-closed and audits before execution | Accepted with documented reasoning | Clean as the review found it. The hook sends an unknown tool to the connector capability, which asks |
| C2 | Informational | Rig runs with no tools, so the hook and the MCP-to-Rig bridge are dormant | Accepted with documented reasoning | See section 6 |
| C3 | Medium | The Rig permission set differed from the sidecar's, and a server's capabilities collapsed into one | Fixed and tested | The mapping now lives in one place in the MCP crate and is used by both engines, the strongest permission wins, and a capability that reaches outside the workspace always asks |

## 6. The skills, MCP, connector, dependency and code quality review

| ID | Severity | Finding | Outcome | What was done |
| --- | --- | --- | --- | --- |
| A1 | High | The permission manifest of a skill was parsed and then ignored | Fixed and tested | A skill has to be switched on, reviewed or approved, in scope and free of a refused permission before it is used. `a_skill_that_declares_a_refused_permission_is_not_used` covers it |
| A2 | High | The `review: pending` marker was a dead flag, and a skill with no marker counted as reviewed | Fixed and tested | The marker is read, the interface shows a skill that needs review and offers an approve button, and a skill that has not been approved holds no permissions at all |
| A3 | High | A skill body went into the system prompt as if it were the system's own words | Fixed and tested | It goes in as reference material inside an untrusted block, the same wrapper the MCP tool results use. `a_skill_body_is_marked_as_reference_material` covers it |
| A4 | High | The enable, disable and scope state for skills was stored and never applied | Fixed and tested | The state decides what is copied into the sidecar home and what goes into the preamble. `a_skill_that_is_switched_off_stays_out_of_the_engine` and `a_skill_scoped_to_another_workspace_stays_out_of_the_engine` cover it |
| A5 | High | A skill's scripts were copied into the sidecar home and could run on the host | Fixed and tested | Executable files are left out of the copy. `a_script_in_a_skill_is_not_copied_into_the_engine` covers it |
| A6 | Low | A truncated skill set was passed to the model without notice | Fixed and tested | The preamble now says how many skills were left out and why, so the model does not claim that no skill covers the task when one does |
| A7 | Low | The add-skill form wrote a `scope` key that the parser ignored | Fixed and tested | The scope the person sets is written into the skill state and is enforced there. The frontmatter key is no longer the only copy |
| A8 | Low | The bundled skills carried no review marker and were never updated | Fixed and tested | Both bundled skills say that they were reviewed, and a copy the person has not touched is refreshed when the embedded copy changes. A copy the person has changed is left alone |
| A9 | Informational | The migration report covers every discovered skill, and the migrated set has no runtime gate | Mitigated with evidence | The report is the inventory of what was brought in and what was refused. An imported skill arrives unreviewed, its declared permissions are moved aside, and it holds no permissions until a person approves it |
| B1 | High | A local MCP server was started as an arbitrary command on this computer with no confirmation and no record | Fixed and tested | The command is confirmed first, the server has to declare the shell permission, the registry refuses a local server that does not, and the command is audited. `a_local_mcp_server_is_refused_until_the_command_is_confirmed` and `a_local_mcp_server_is_audited_with_its_command` cover it |
| B2 | High | The network policy was checked against the address as it was typed, so a name that resolved to a private address passed | Fixed and tested | The name is resolved first, and the check runs on add, on start, on probe and on every request |
| B3 | Medium | The HTTP transport did not re-check the policy when it sent a request | Fixed and tested | It re-checks on every request |
| B4 | Medium | An OAuth server could point the sign-in at another site through its own metadata | Fixed and tested | The endpoints have to share the origin of the issuer |
| B5 | Low | The proof key of a sign-in stayed in memory for good | Fixed and tested | A sign-in is forgotten after ten minutes |
| B6 | High | The Slack callback never checked the proof it handed out | Fixed and tested | It does now, and a callback without the right proof is refused. `a_slack_callback_without_the_right_proof_is_refused` covers it |
| B7 | Medium | The token and the OAuth client details stayed in the vault after a server was removed | Fixed and tested | They are taken with it. `removing_an_mcp_server_takes_its_secrets_with_it` covers it |
| B8 | Medium | A tool description could tell the model to ignore what it was told | Fixed and tested | A tool whose description or input schema tries that is refused |
| B9 | Low | Nothing was written down when a server was added, removed, started, stopped or signed in | Fixed and tested | All of it is in the audit log, with the server id and the transport |
| B10 | Informational | An action the approval bridge does not recognise falls back to the connector capability | Accepted with documented reasoning | The path already fails closed, because the connector capability asks. A test now says so |
| B11 | Low | The sidecar is not given XELOXY's MCP servers, so the tool set differs between the two engine paths | Accepted with documented reasoning | See section 6 of this document, under the parity gap |
| C1 | Medium | No dependency advisory scan was available | Fixed and tested | The scan is installed and run against the lock file. It found one real advisory, a stack overflow in the URL crate on a nested `blob:` address, and the crate was moved to the fixed release. The scan now reports no advisory against the build |
| C2 | Medium | The bill of materials and both notice files were written by hand and had fallen behind the lock file | Fixed and tested | A generator reads the resolved graph and writes the bill of materials and both notice files, and it stops when the numbers do not agree. A check mode says whether the files still match the lock file |
| C3 | Low | Two majors of several crates sat in the graph, and the two reqwest majors meant two TLS stacks in one binary | Mitigated with evidence | The versions that can be aligned are aligned: reqwest is on 0.13 and dirs on 7, so one TLS stack and one copy of each remain. The rest are held by the window toolkit and the engine framework, and the reason for each is written down in `docs/BACKEND_GAP_MAP.md` |
| C4 | High | The Kiri isolation switches were saved to the profile and read by nothing | Fixed and tested | The switches, the cards that described them and the per-server isolation box are gone, and the page says plainly that nothing runs inside a container in this build |
| C5 | Low | The skills screen offered an import from a folder that no code carried out | Fixed and tested | The button is gone |
| C6 | Low | Nine declared dependencies were named by no code | Fixed and tested | Seven are gone. The two that were kept were checked and are used: the engine crate logs through `tracing`, and the security crate uses `tempfile` in nineteen places, including the self dependency that switches on its test support |
| C7 | Informational | The advisory scan reports eight warnings: seven crates that are no longer maintained, and one unsound crate | Accepted with documented reasoning | See section 6 of this document, under the dependency graph |
| C8 | Low | The sidecar's output was written to the log as it came, so a key the sidecar printed would be written down in plain text | Fixed and tested | The output goes through the redactor, which knows the sidecar password and the provider keys |

### A finding from the pre-release cleanup

This one was not in the three reviews. It was found while the machine was
being cleaned up for the release, and it is recorded here so that the register
is complete.

| ID | Severity | Finding | Outcome | What was done |
| --- | --- | --- | --- | --- |
| D1 | Low | The test suite wrote to the machine-wide Windows credential manager and left every entry behind, so the person's credential store filled up with test entries that meant nothing | Fixed and tested | A test vault now removes every credential it created when the last copy of it is dropped, so the cleanup happens when the test finishes rather than when the test remembers to do it. Every test that touches the real store uses it: the six helpers in the interface crate, the engine supervisor tests, the connector token tests and the migration import test. `a_test_vault_removes_its_credentials_when_it_is_dropped` covers it, and the three hundred and thirty-two entries the old harness had already left on this machine were removed |

### Findings from the release work

These four were found while the release was being put together. They are
recorded here so that the register is complete.

| ID | Severity | Finding | Outcome | What was done |
| --- | --- | --- | --- | --- |
| D2 | Medium | A provider key written by another tool could not be read, because the Windows credential manager stores it as UTF-16LE and the vault read it as UTF-8, so the key reached the child process with NUL bytes in it and the engine refused to start | Fixed and tested | The vault reads a UTF-16LE blob as the text it holds, and refuses a blob that is neither UTF-8 nor UTF-16LE text. The engine refuses a value that holds a NUL byte and says so in the log, rather than failing the whole start. `a_utf16le_blob_is_read_as_the_text_it_holds` and `an_environment_value_with_a_nul_byte_is_refused` cover it |
| D3 | Medium | Closing the window left the program and the engine running, because the tray icon keeps the event loop alive, and the engine child was left behind | Fixed and tested | The desktop shell stops the engine before it exits, and the tray's quit entry does the same. The gate is a close request to the window leaving neither the program nor the engine running |
| D4 | Medium | The installer could not replace itself, because Windows will not let a running program be overwritten, so an upgrade run from the folder it installs into failed | Fixed and tested | The old file is renamed beside the new one, which Windows does allow, and a second copy of the installer removes it once the first has gone. The same arrangement lets the uninstaller remove itself |
| D5 | Medium | The engine watch loop could start a fresh engine after the app had already stopped the old one, so closing the window could leave a child behind with the provider keys in its environment | Fixed and tested | A stopped supervisor stays stopped. The flag goes up before the stop takes the lifecycle lock, a start refuses to run once it is set, and the watch loop gives up instead of waiting out its backoff and starting again. `a_stopped_supervisor_does_not_start_again` and `the_watch_loop_gives_up_after_a_stop` cover it |

## 7. The accepted design, and why it is safe to keep

Fourteen findings are accepted rather than closed. Each one is a deliberate
decision, and each one is written down here so that a later reader does not
have to rediscover the reasoning.

**The local API has no authentication (A9).** The app is the trust boundary.
The API listens on loopback, refuses a request whose host is not loopback,
refuses a request whose origin is not the app's own origin, and is behind the
profile lock while the profile is locked. Any process running as the same
user can drive the whole API, and that is the boundary the product states.
The one control in that list that was weaker than it read, the prefix origin
match, has been replaced with an exact one.

**The profile export carries the conversation database, the audit log and the
vault name index (AUD-11).** Secrets stay in the Windows credential store and
are not part of the export, so the archive holds no API key. The rest is what
a backup is for. It is worth stating plainly because an export is the kind of
file people share when they ask for help, and the conversation database is
more revealing than the profile settings suggest.

**The CLI serves on a fixed port (A4).** The desktop shell binds port zero
and takes the port the operating system hands out, so the port changes on
every launch. The fixed port of 4173 belongs to the command line interface,
which is a development and power-user surface. The exact origin check is what
stops a page on another site from using it, and the OAuth callback no longer
reflects anything, so the port is no longer handed to a remote party.

**The sidecar password travels in the child environment and in Basic-auth
headers (B3).** The password is not on the command line, so it does not show
up in the process list, and the debug form of the client redacts it. It is
there to stop a page in the person's browser from talking to the sidecar. It
is not a boundary between two programs running as the same user, and it is
not claimed to be.

**The engine port is reported on an unauthenticated endpoint (B8).** Reading
the port does not get a caller any further, because the sidecar still wants
the password. The port is reported so that the person can see it.

**Rig runs with no tools, so the Rig hook and the MCP-to-Rig bridge are
dormant (C2).** The Rig engine is built with an empty tool list. The gap
between the two engine paths is a parity gap, not a hole: the approval gate
now sits inside the tool-running path itself, so the first tool call will ask
when the bridge is wired, rather than running silently.

**The sidecar is not given XELOXY's MCP servers (B11).** The same parity gap,
seen from the other side. The MCP servers a person configures are reachable
through XELOXY's own agent path, where the gate applies. A session that runs
inside the sidecar has no MCP tools at all. Wiring the servers into the
sidecar configuration is a product decision for the release review, not a
security fix.

**The approval bridge falls back to the connector capability (B10).** An
action the bridge does not recognise is treated as a connector call, and a
connector call asks. The path fails closed, and a test now says so.

**The dependency graph still holds eight advisory warnings (C7).** Six of the
seven unmaintained crates and the one unsound crate are not in the Windows
build at all: `cargo tree` for the Windows target does not hold `chrono-tz`,
`humantime`, `number_prefix`, `paste`, `proc-macro-error`,
`unsafe-libyaml`, `glib` or `zbus`. The seventh is `chrono`, the date
library, which is used in fifty-five places across twenty-four files and has
no fixed release. It is accepted with the reason written down rather than
left as an open finding.

**The clean items (B4, B5, B6, B7, C1).** These were checked and found to
hold up. They are recorded here so that the register is complete, not because
anything needs to change.

## 8. The finding that Stage D closed

**B1, Medium: the sidecar binary was taken from `PATH` and executed before it
is validated.**

The search order in `crates/xeloxy-engine/src/config.rs` was an explicit
path, then `XELOXY_OPENCODE_BIN`, then `opencode2` on `PATH`, then the
desktop application's own sidecar. A folder on `PATH` that the person can
write to, which is common for a downloads folder or a project tool folder,
could hold an `opencode2.exe` that was executed the first time the engine
started.

This could not be closed inside the repository alone, because the binary that
would be preferred was not ours. The sidecar that was installed belonged to
another application, and the release had to ship an OpenCode V2 build that
XELOXY owns.

Stage D closed it. The release now carries its own OpenCode V2 build at
`engine/opencode2.exe` beside the program, the installer writes the path of
the binary it shipped into the profile configuration, and the resolver looks
at an explicit path first, ahead of `PATH`. The order is now:

1. the path in the profile configuration,
2. `XELOXY_OPENCODE_BIN`,
3. the engine that was shipped beside the program,
4. `opencode2.exe` on `PATH`,
5. `opencode2.cmd` on `PATH`,
6. a sidecar a desktop application installed under its own program folder,
7. the engine such an application installed as an npm package.

The last two are found by shape rather than by the name of any one
application, so no other product's install layout is carried in this
source. `XELOXY_OPENCODE_BIN` is the override for anything they do not
cover.

The evidence is in the release gate for Stage D. The installed profile names
the shipped binary, the running engine reports that same path, the engine
reports its own version as `2.0.26`, and all four readiness rungs are true.
The tests are `the_engine_beside_the_program_is_found_before_the_path`,
`an_explicit_path_still_wins_over_the_bundled_engine`,
`the_environment_override_still_wins_over_the_bundled_engine` and
`a_program_folder_without_an_engine_does_not_invent_one`.

Four things came out of the same work and are recorded here because they were
found while the release was being put together.

**A credential written by another tool could not be read.** The provider key
in the Windows credential manager had been written by `cmdkey`, which stores
the value as UTF-16LE. The vault read the blob as UTF-8, which accepts the
NUL bytes, so the key reached the child process with NUL bytes in it and the
engine refused to start. The vault now reads a UTF-16LE blob as the text it
holds, and the engine refuses a value that holds a NUL byte instead of
failing the whole start. The tests are
`a_utf16le_blob_is_read_as_the_text_it_holds`,
`a_blob_that_is_neither_text_form_is_refused` and
`an_environment_value_with_a_nul_byte_is_refused`.

**Closing the window left the engine running.** The tray icon keeps the event
loop alive, so closing the window did not end the program, and the engine
child was left behind. The desktop shell now stops the engine before it
exits, and the tray's quit entry does the same. The proof is in the release
gate: a close request to the window leaves neither the program nor the engine
running.

**The installer could not replace itself.** Windows will not let a running
program be overwritten, so an upgrade run from the folder it installs into
failed. The old file is now renamed beside the new one, which Windows does
allow, and a second copy of the installer removes it once the first has gone.
The same arrangement lets the uninstaller remove itself. The proof is in the
release gate: the upgrade run from the staged folder reported that four files
were upgraded, and the folder held no leftover file afterwards.

**The engine watch loop could undo the shutdown.** The supervisor watches the
engine and restarts it when it dies unexpectedly, and it waits out a backoff
delay before it does. A stop that landed during that delay was undone: the
loop woke up, started a fresh engine, and the app exited with that child
still running and the provider keys in its environment. A stopped supervisor
now stays stopped. The flag goes up before the stop takes the lifecycle lock,
a start refuses to run once it is set, and the watch loop gives up rather than
waiting out its backoff and starting again. The tests are
`a_stopped_supervisor_does_not_start_again` and
`the_watch_loop_gives_up_after_a_stop`. The proof is in the release gate: a
close request to the window leaves neither the program nor the engine running,
and the engine process is gone from the process list afterwards.

## 9. The evidence

The work was done in eleven batches. Each one was committed on its own, with
its own tests, and each one was put through the same gates.

| Batch | What it closed | Commit |
| --- | --- | --- |
| 1 | The webview and local API boundary: A1, A2, A5, A6, A10, A11, AUD-05 | `fix(security): close the first batch of the audit` |
| 2 | The DOM sinks and the skill frontmatter: A7, AUD-06, the frontmatter half of AUD-02 | `fix(security): close the second batch of the audit` |
| 3 | The skills path: A1, A2, A3, A4, A5, A7, AUD-01, AUD-02 | `fix(security): close the third batch of the audit` |
| 4 | The MCP and connector path: B1 to B9 | `fix(security): close the fourth batch of the audit` |
| 5 | The crypto, the temporary files, the vault and the sidecar rule: AUD-07, AUD-08, AUD-10, AUD-12, B2, B9 | `fix(security): close the fifth batch of the audit` |
| 6 | The honesty and the dead controls: C4, C5, C8, and the fixtures switch | `fix(security): close the sixth batch of the audit` |
| 7 | The dependency graph, the bill of materials and the notices: C1, C2, C3, C6, and the URL advisory | `fix(security): close the seventh batch of the audit` |
| 8 | The remaining open findings: AUD-03, AUD-04, AUD-09, A6, A8, and the skill permission rule | `fix(security): close the eighth batch of the audit` |
| 9 | The credential store the test suite left behind: D1 | `fix(security): stop the test suite leaving credentials behind` |
| 10 | The release engine and the installer: B1, the credential blob, and the shutdown path | `fix(release): ship the engine and close the last audit finding` |
| 11 | The watch loop that could undo the shutdown, and the dependency check that could not see the shipped engine | `fix(release): keep a stopped engine stopped and find the shipped one` |

The gates that were run after the last batch:

- `cargo fmt --all` and `cargo clippy --workspace --all-targets -- -D warnings`,
  both clean.
- `cargo test --workspace`, with 1117 tests passing, none failing and the two
  that were already ignored still ignored. This was the audit-gate count at
  the time; the later release gate reports 1,126 passed and is recorded in
  `docs/BUILD_STATUS.md`.
- The count of entries in the Windows credential manager, read before and
  after the test suite ran, which was the same both times.
- A release build of the desktop shell.
- The smoke test, the screen crawler and the visual comparison against the
  approved baseline.
- `cargo audit` against the lock file, which reports no advisory against the
  build. A new advisory, RUSTSEC-2026-0594 in `cookie` 0.18.2, appeared while
  the final gate was running. The crate is pulled in by Tauri and Wry, and
  the fixed release 0.18.3 is inside the same version range, so the lock file
  was moved to it. The eight warnings that were already accepted are still
  reported and are unchanged.
- `python tools/security/make-sbom.py --check`, which says that the bill of
  materials and the notices still match the lock file.
- The secret scan over the staged changes.
- The Stage D release gate, which installs the release into an isolated
  folder on the E: drive with a temporary profile, starts it, and checks that
  the engine that runs is the one that was shipped.

The register in `docs/BACKEND_GAP_MAP.md` holds the same outcomes in a
shorter form, with the file and the test for each one.

## 10. What this audit did not settle

- The OpenCode V2 sidecar is a separate program. Its own handling of skill
  frontmatter, of the permission rules in `opencode.json`, of its loopback
  checks and of its password was not read from this repository. The findings
  that depend on it are marked as such above.
- The `xeloxy-workspace`, `xeloxy-memory` and `xeloxy-py` crates were
  outside the scope of the three reviews. They are reachable from the API
  surface and deserve their own pass before the release.
- The camera and microphone paths were reviewed in source but not exercised
  against real hardware. That proof needs a person and a device.
- The reviews were static. The live gates in section 9 are what turned the
  code changes into evidence, and they cover the paths the app actually
  takes.
