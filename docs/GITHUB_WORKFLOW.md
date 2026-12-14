# GitHub workflow

The source is hosted in a public, open-source repository. This records how it
is set up, what was done to it, and the rules that keep it healthy.

## The repository

| | |
| --- | --- |
| Account | `sajjad-rabby` |
| Repository | `xeloxy-agent-app` |
| Visibility | Public, verified through the GitHub API and an unauthenticated fetch |
| Default branch | `main` |
| Branch pushed | `main` |
| Remote URL | `https://github.com/sajjad-rabby/xeloxy-agent-app.git` |
| Licence | MIT |

The remote URL contains no token. The repository holds the source project,
not just compiled executables. Binaries are delivered as GitHub Release
assets; see [`DISTRIBUTION.md`](DISTRIBUTION.md).

### One branch, and why

`main` is the only long-lived branch. The repository previously carried
`wip/phase0-2026-11-07` alongside `main`; both were consolidated into `main`
on 2026-12-14 and the duplicate remote branch was deleted. Documents in this
repository that still name `wip/phase0-2026-11-07` are **dated records** of
the state at the time of that build or audit — they say where the work was
that day, not where it is now.

## Access

The repository is public, so anyone can read, clone and fork it. Writing is
granted explicitly.

| | |
| --- | --- |
| Model | GitHub collaborators, added by the maintainer |
| Permission | Write for contributors. The owner (`sajjad-rabby`) keeps admin. |
| Review | The maintainer reviews and merges every pull request; see [`CODEOWNERS`](../CODEOWNERS) for who is asked per path. |
| Branch protection | **Active on `main`** — three required status checks, one code-owner approval, linear history, no force pushes. |

### What the branch protection enforces

`main` is protected, and the server refuses the merge rather than asking
politely:

| Rule | Setting |
| --- | --- |
| Required status checks | `fmt, clippy and test`, `interface unit tests`, `computer plugin` |
| Strict checks | On — the checks must have run against the current head of the branch |
| Required reviews | One approving review from a code owner |
| Stale approvals | Dismissed when new commits land |
| Conversation resolution | Required before the merge |
| Required linear history | On — squash or rebase, never a merge commit |
| Force pushes | Not allowed on `main` |
| Branch deletion | Not allowed on `main` |
| Enforced for admins | Off — the maintainer ships releases by pushing directly |

The last row is the one deliberate exception. The owner is the only person
who can approve a release at short notice, and a rule that makes the owner
unable to ship is a rule that gets bypassed. Every other contributor is
subject to the whole set.

### The `admin` role for a collaborator

GitHub refuses `admin` and `maintain` on a repository owned by a personal
account — *"Cannot assign … permission of admin"*. `write` is the most a
collaborator can be given here. The owner remains the admin, so the practical
arrangement is the normal one: the contributor develops and opens pull
requests, the owner reviews and merges.

Because `write` cannot open settings, the contributor team carries the work
through pull requests and code ownership rather than through repository
administration.

## Authentication

The maintainer holds a personal access token in a local credential file
**outside** the repository. During release verification, both candidates were
read in memory with whitespace and line endings normalized to a single line,
then checked against the GitHub user endpoint. Both authenticated as
`sajjad-rabby`. Their values were never printed, logged, committed or placed
in the conversation.

Authentication uses the token through a short-lived process environment and
standard input. It is never placed in a command-line argument, a URL, a git
configuration file, a commit message or a document. Git Credential Manager
stores it in the Windows credential store, not in plaintext. No insecure
plaintext storage is enabled.

The account identity was verified through the GitHub API as `sajjad-rabby`.
The repository at `sajjad-rabby/xeloxy-agent-app` was verified as public and
the validated token had push permission. The token was checked against the
tracked files after the push and was not found.

## The history scrub

On 2026-12-14 the full history was rewritten. A credential-shaped NVIDIA
fixture in `crates/xeloxy-security` had been committed in an early commit and
was present in the published history of all 207 commits.

The rewrite did three things:

1. **Purged the credential.** Every commit in every branch was rewritten so
   that no credential-shaped literal appears in any blob, in any commit, at
   any point in the history.
2. **Kept the tests honest.** The redaction tests that needed a credential
   shape now assemble it at run time, so the tree holds no credential-shaped
   string at all. The tests still exercise exactly what they exercised
   before.
3. **Kept the history intact.** All 207 commit subjects and both tags
   (`backup/pre-hermes-upgrade-46f81c6` and `baseline/pre-upgrade`) survived
   the rewrite. A full pre-rewrite bundle was taken and verified first.

The result was force-pushed with `--force-with-lease`, and the duplicate
remote branch was deleted. The old history is not reachable from the
repository any more.

### Why the fixtures were rewritten rather than the scanner weakened

The repository's own `tools/security/scan-staged-secrets.ps1` flagged the
deliberate test fixtures as credentials. That meant **any** contributor
commit touching `crates/xeloxy-security` was blocked by the repository's own
gate. The scanner patterns were left strict and the fixtures were changed to
be assembled at run time instead. The gate is now a gate, not an obstacle.

## Checks before every push

- The staged secret scan reports `SECRET_SCAN_CLEAN`.
- A read-only review of the repository history finds no credential.
- No local profile, user database, private log, build cache, staging install
  or release test profile is tracked.
- The `.gitignore` excludes the target folder, local logs, the visual output,
  the provider key file and the generated installer payload.

Because the repository is public, these checks are not optional polish. Every
commit in the published history is readable by anyone, forever, and a
credential that reaches the history has to be rewritten out of it.

## Rules for future work

- Use reviewed commits and deliberate pushes. Do not push automatically after
  every file change.
- Run the staged secret scan before every commit.
- Never place the GitHub token in the installer, the application, a customer
  configuration or a release package.
- **A leaked credential is the one exception to "never rewrite history."**
  If a credential reaches the history, purge it, take a verified backup
  first, and force-push. A published history cannot be un-leaked; a rewritten
  one can.
- People who install XELOXY do not need repository access or GitHub
  authentication. Source control and binary distribution are separate.

## What the token is not for

The token is a developer-side credential for authenticated source operations.
It is not a customer download mechanism, not a licence service and not a
public binary host. Release assets are served by GitHub Releases, not by a
personal access token.
