# Private GitHub workflow

The source is hosted in a private, invite-only repository. This records how it
is set up, what was done to it, and the rules that keep it private.

## The repository

| | |
| --- | --- |
| Account | `sajjad-rabby` |
| Repository | `xeloxy-agent-app` |
| Visibility | Private, verified through the GitHub API |
| Default branch | `main` |
| Branch pushed | `main` |
| Remote URL | `https://github.com/sajjad-rabby/xeloxy-agent-app.git` |

The remote URL contains no token. The repository holds the source project,
not just compiled executables.

### One branch, and why

`main` is the only long-lived branch. The repository previously carried
`wip/phase0-2026-11-07` alongside `main`; both were consolidated into `main`
on 2026-12-14 and the duplicate remote branch was deleted. Documents in this
repository that still name `wip/phase0-2026-11-07` are **dated records** of
the state at the time of that build or audit — they say where the work was
that day, not where it is now.

## Access

Access is by invitation only. The maintainer grants collaborator access to
the people building XELOXY; nobody can find the repository, guess it, or
sign up for it.

| | |
| --- | --- |
| Model | GitHub collaborators, added by the maintainer |
| Permission | Write for contributors. The owner (`sajjad-rabby`) keeps admin. |
| Review | The maintainer reviews and merges every pull request; see [`CODEOWNERS`](../CODEOWNERS) for who is asked per path. |
| Branch protection | **Not available on this plan** — see below. |

### Two limits of the current plan

The repository is on the **GitHub Free** plan, and it stays private. Two
things that are normally part of "a protected branch" cannot be done there:

1. **Branch protection and rulesets.** GitHub returns *"Upgrade to GitHub
   Pro or make this repository public to enable this feature."* The
   repository is not being made public, so the gates are enforced by CI on
   every pull request, the pull request template, and the maintainer's
   review instead. When the project moves to a paid plan, `main` gets the
   protection rules and the CI checks become required.
2. **The `admin` role for a collaborator.** GitHub refuses it on a
   repository owned by a personal account — *"Cannot assign … permission of
   admin"* — and refuses `maintain` for the same reason. `write` is the
   most a collaborator can be given here. The owner remains the admin, so
   the practical arrangement is the normal one: the contributor develops and
   opens pull requests, the owner reviews and merges.

Neither limit is a reason to make the repository public. The private
repository is the point.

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
The repository at `sajjad-rabby/xeloxy-agent-app` was verified as private and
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

## Rules for future work

- Keep the repository private. Never make it public.
- Use reviewed commits and deliberate pushes. Do not push automatically after
  every file change.
- Run the staged secret scan before every commit.
- Never place the GitHub token in the installer, the application, a customer
  configuration or a release package.
- **A leaked credential is the one exception to "never rewrite history."**
  If a credential reaches the history, purge it, take a verified backup
  first, and force-push. A published history cannot be un-leaked; a rewritten
  one can.
- Customers do not need repository access or GitHub authentication. Private
  source control is separate from customer binary distribution.

## What the token is not for

The token is a developer-side credential for authenticated source operations.
It is not a customer download mechanism, not a licence service and not a
public binary host. A private repository is not a secure customer download
server, and no claim is made that it is one.
