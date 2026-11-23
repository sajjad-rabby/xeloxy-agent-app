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

The developer supplied a credential file at `D:\Xeloxy\private`, which held a
single fine-grained personal access token. The file was inspected by name and
metadata only. Its value was never printed, logged or placed in the
conversation.

Authentication used the token through a short-lived process environment and
standard input. It was never placed in a command-line argument, a URL, a git
configuration file, a commit message or a document. Git Credential Manager
stored it in the Windows credential store, not in plaintext. No insecure
plaintext storage was enabled.

The account identity was verified through the GitHub API as `sajjad-rabby`.
The token was checked against the tracked files after the push and was not
found. The three directive files were left untracked and were not pushed.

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
