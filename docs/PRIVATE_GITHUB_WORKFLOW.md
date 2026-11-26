# Private GitHub workflow

The source is hosted in a private repository. This records how it was set up
and the rules that keep it private.

## The repository

| | |
| --- | --- |
| Account | `sajjad-rabby` |
| Repository | `xeloxy-agent-app` |
| Visibility | Private, verified through the GitHub API |
| Branch pushed | `wip/phase0-2026-11-07` |
| Remote head | `dffa0153ee91136b735a9562af2557a2f423f375` at the time of the first push |
| Remote URL | `https://github.com/sajjad-rabby/xeloxy-agent-app.git` |

The remote URL contains no token. The repository holds the source project,
not just compiled executables.

## Authentication

The developer supplied a credential file at `D:\Xeloxy\private`. It contains
two personal access-token entries: one classic token and one fine-grained
token. During release verification, both candidates were read in memory with
whitespace and line endings normalized to a single line, then checked against
the GitHub user endpoint. Both authenticated as `sajjad-rabby`. Their values
were never printed, logged or placed in the conversation.

Authentication uses the token through a short-lived process environment and
standard input. It is never placed in a command-line argument, a URL, a git
configuration file, a commit message or a document. Git Credential Manager
stores it in the Windows credential store, not in plaintext. No insecure
plaintext storage is enabled.

The account identity was verified through the GitHub API as `sajjad-rabby`.
The repository at `sajjad-rabby/xeloxy-agent-app` was verified as private and
the validated token had push permission. The token was checked against the
tracked files after the push and was not found. At the time of the first push,
the three directive files were left untracked and were not pushed; the later
release directive file is also untracked. No release commit or push was made.

## Checks before the first push

- The staged secret scan reported `SECRET_SCAN_CLEAN rules=12`.
- A read-only review of the repository history found no real credential.
  The credential-shaped strings in the history are shapeless test fixtures
  and redaction patterns, not secrets.
- The historical NVIDIA-shaped fixture is a known user decision. History was
  not rewritten.
- No local profile, user database, private log, build cache, staging install
  or release test profile was tracked.
- The `.gitignore` excludes the target folder, local logs, the visual output,
  the provider key file and the generated installer payload.

## Rules for future work

- Keep the repository private. Never make it public.
- Use reviewed commits and deliberate pushes. Do not push automatically after
  every file change.
- Do not force-push, delete branches or rewrite accepted commits.
- Run the staged secret scan before every commit.
- Keep the directive files untracked.
- Never place the GitHub token in the installer, the application, a customer
  configuration or a release package.
- Customers do not need repository access or GitHub authentication. Private
  source control is separate from customer binary distribution.

## What the token is not for

The token is a developer-side credential for authenticated source operations.
It is not a customer download mechanism, not a licence service and not a
public binary host. A private repository is not a secure customer download
server, and no claim is made that it is one.
