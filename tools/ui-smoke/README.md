# XELOXY UI smoke test

A smoke test that drives the **real** desktop shell — the Tauri WebView2 — over
the Chrome DevTools Protocol. It is the check that runs before every UI commit.

It exists because the failures this app has actually had are quiet ones: a
JavaScript error stops the whole module so no button works, a renamed element
id makes a render a silent no-op, and a control that is in the markup but has no
handler still looks finished in the source. None of those show up in a Rust
test.

## Running it

The shell has to be running with the debugging port open:

```powershell
$env:XELOXY_HOME = "E:\Xeloxy Agent APP\.local\profiles\profile-smoke"
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222"
$env:WEBVIEW2_USER_DATA_FOLDER = "E:\Xeloxy Agent APP\.local\cache\webview2-smoke"
& "E:\Xeloxy Agent APP\target\debug\xeloxy-desktop.exe"
```

Then, in another shell:

```powershell
node tools/ui-smoke/smoke.js
```

If the profile has a password, the app opens on the sign-in gate. The test
signs in the way a person does, so it needs that password:

```powershell
$env:XELOXY_SMOKE_PASSWORD = "the local profile password"
node tools/ui-smoke/smoke.js
```

Without it the test still runs, but it says so and the checks run behind the
gate, where the shortcuts are deliberately dead.

Options:

| Option | Meaning |
|---|---|
| `--port 9222` | The debugging port. Also read from `XELOXY_CDP_PORT`. |
| `--shots <folder>` | Save a screenshot of the final state into that folder. |

The script prints one line per check and exits `0` when every check passes and
`1` when one fails, so it can gate a commit.

## What it checks

- **No console errors**, exceptions or log errors, before and after the test
  drives the interface.
- **Every nav view** switches and renders real content, not an empty shell.
- **The MCP sheet**: the title, the two types, that only the fields of the
  chosen type are shown, that Test connection, Cancel and Add server are
  visible without scrolling, and that the allowed origin is filled in from the
  URL.
- **The empty state**: the app opens on the new-chat shape with four visible
  starter cards.
- **The composer**: a starter card fills the composer and sends nothing.
- **Chat**: a message gets a real reply from the engine, and the empty state
  ends when the transcript starts.
- **The model that answered**: the chosen model and the model that actually
  answered are both shown, and the status chip names the engine and its state.
- **The avatar dock**: the stage minimises to a dock and comes back, with the
  icon following the state.
- **The approval gate**: the endpoint answers and reports how many requests
  are waiting.
- **Conversations**: a row offers rename, pin and delete, a rename shows in
  the rail, pinning moves the conversation into its own group and out of
  Recent, unpinning returns it, and deleting asks in the app's own dialog and
  leaves the conversation alone when cancelled.
- **Drafts**: a draft stays with its conversation when you come back to it.
- **The command palette**: Ctrl+K opens it with the screens, the conversations
  and the actions, it filters as you type, Enter runs the selected entry,
  Ctrl+N opens the new-session dialog, and Ctrl+Shift+F opens the session
  search the rail button promises.
- **The room comes back as it was left**: the stage is still minimized after
  the page is opened again, the top bar names the project that is open, and the
  project that was open last is the one that opens now.
- **The effort follows the model**: choosing a model names it in the composer,
  and an effort the new model does not take is reset with a notice. The model
  is put back afterwards, so the next run starts where this one did.
- **The approval gate**: every request says whether it is still waiting or was
  left over from a previous run, and withdrawing a grant says what happened
  to the sidecar's own memory of it.

## Fixtures

`fixtures/` holds two small servers used to produce **real** states rather than
staged ones:

| Fixture | What it is | What it proves |
|---|---|---|
| `mcp-echo-server.js` | A real MCP server over stdio. It answers `initialize` and `tools/list` and nothing else. | A local server reaches the **Connected** state. |
| `mcp-unauthorized-server.js` | An HTTP server that answers 401 to everything. | A remote server reaches the **Needs sign-in** state, because the supervisor reads a 401 that way. |

Neither has any dependency, so the test needs nothing installed.

## Notes

- The test uses the live profile, so it creates real conversations in the
  session store. Point `XELOXY_HOME` at a throwaway profile when the history
  matters.
- The chat check needs an engine that can answer. Without one it fails with
  "a message gets a reply from the engine", which is the honest result.
- The stage is remembered between runs, so the test puts it back the way it
  is normally used before it measures anything. A test that depends on what
  the last run left behind is not a test.
