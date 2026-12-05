# Pull request

## What this changes

<!-- One paragraph. What is different after this pull request, and why. -->

## Why now

<!-- The problem this solves, or the request it answers. If it fixes a
     defect, say what was broken and how it is known to be fixed. -->

## The gates

<!-- All four have to pass. Say what you ran. -->

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] `node --test tools/ui-smoke/*.test.mjs`
- [ ] The UI smoke suite, with the shell running (`node tools/ui-smoke/smoke.js`)

<!-- Paste the counts, not just the ticks. -->

```
clippy:
tests:
smoke:
```

## The diff

- [ ] No secret, no profile file, no run log, and no screenshot of somebody
      else's machine in the diff
- [ ] `docs/` updated where the change makes a document wrong
- [ ] A document that is now superseded was moved to `docs/history/` with its
      date, rather than left to be found and believed
- [ ] The version bumped in `Cargo.toml` when the change ships in a new
      release

## The interface

<!-- Only if the interface changed. -->

- [ ] The change is drawn from the store into `#root`, and not through a
      second draw path
- [ ] An action that awaits something before it changes the screen calls
      `render()` afterwards — the click is drawn before the wait, so an
      action that changes the view after an `await` without drawing it is a
      dead button
- [ ] A new screen has a module in `modules/views/` and a route in
      `modules/render.js`
- [ ] The smoke suite covers the new behaviour in the running application

## The capture

<!-- Only if the interface changed visibly. -->

- [ ] The screenshots in `docs/screenshots/` were regenerated
- [ ] The captures were checked with the pixel analyzer, not with an eye
