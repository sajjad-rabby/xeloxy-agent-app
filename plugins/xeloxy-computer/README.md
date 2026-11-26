# XELOXY OpenCode computer plugin

This directory contains a local, XELOXY-owned OpenCode V2 server plugin. It exposes
exactly seven model-facing computer tools and forwards them to a dedicated,
authenticated loopback bridge:

- `computer_discover`
- `computer_open`
- `computer_observe`
- `computer_act`
- `computer_zoom`
- `computer_status`
- `computer_close`

The plugin contains no computer-control implementation and no bridge listener. A
XELOXY desktop bridge must own the broker, lease selection, native helper,
window identity, request/receipt generation, and cleanup state.

## Security boundary

The plugin keeps authority and credentials outside model arguments:

- The OpenCode executor reads `call.sessionID` from trusted call context.
- The plugin resolves bounded `parentID` ancestry from trusted OpenCode session
  state and sends it in a separate `trusted_scope` object.
- Model arguments cannot contain session, root, parent, native-window,
  request, receipt, grant, lease, bridge, or credential fields.
- `observation_id` is the one intentional model-visible capability. It is a
  one-use observation fence, not an ownership or native-session identifier.
- The bridge URL and bearer token are read only from process environment
  variables. They are never accepted as tool arguments or plugin options.
- The bearer token is redacted from bridge text and error messages.

The bridge must independently validate the trusted scope. In particular, it
must derive the canonical root from XELOXY's persisted conversation binding and
trusted ancestry, verify any root/parent hints, map public app identifiers to
native identity, select the current lease without a model-provided lease or
native id, and generate request and receipt ids itself.

## Environment

The OpenCode V2 child process must receive fresh values for both variables on
every launch:

```text
XELOXY_COMPUTER_BRIDGE_URL=http://127.0.0.1:<port>/v1/computer/calls
XELOXY_COMPUTER_BRIDGE_TOKEN=<fresh per-launch bearer token>
```

The URL is deliberately strict. The plugin accepts only:

- `http://127.0.0.1:<port>/v1/computer/calls`
- `http://[::1]:<port>/v1/computer/calls`

It rejects `localhost`, HTTPS, remote hosts, URL credentials, redirects,
missing or invalid ports, query strings, fragments, and every other path.

Do not put the token in `opencode.json`, `opencode.jsonc`, source code, logs,
tool arguments, or a persisted task checkpoint. Start or restart the OpenCode
child with the fresh environment values when the bridge rotates its token.

## OpenCode V2 integration

This work does not modify the application's OpenCode configuration. Load the
local package through the V2 sidecar's `plugins` configuration, using an
absolute path or a copied package location. Example:

```jsonc
{
  "$schema": "https://opencode.ai/config.json",
  "plugins": [
    {
      "package": "E:/Xeloxy Agent APP/plugins/xeloxy-computer"
    }
  ]
}
```

The package exports its server part from `./src/index.ts` and has no runtime
dependencies. Its plugin id is `xeloxy.computer`.

## Request contract

Each tool invocation becomes one strict POST request to the configured bridge:

```json
{
  "protocol": "xeloxy.computer-use/1",
  "operation": "computer_open",
  "trusted_scope": {
    "session_id": "ses_trusted_requesting_session",
    "canonical_root_session_id": "ses_trusted_canonical_root",
    "parent_session_id": "ses_trusted_immediate_parent"
  },
  "arguments": {
    "app_id": "public-app-identifier",
    "purpose": "Open the invoice and verify its total"
  }
}
```

Rules:

- The top-level request has exactly `protocol`, `operation`, `trusted_scope`,
  and `arguments`.
- `operation` is one of the seven tool names.
- `trusted_scope` is produced by the plugin, not the model.
- `arguments` is closed and validated per operation.
- `computer_act.action` is normalized to `computer_act.actions` with one
  action before forwarding.
- The plugin does not add a request id or receipt id. The bridge generates
  them.

The bridge should authenticate with `Authorization: Bearer <token>` before
reading the body or changing broker state. Redirects are not followed.

## Response contract

The bridge keeps its compact text/image wire format:

```json
{
  "content": [
    { "type": "text", "text": "..." },
    { "type": "image", "data": "<base64>", "mimeType": "image/png" }
  ],
  "isError": false
}
```

`isError` is optional. The plugin adapts this response to the OpenCode V2
`Tool.Result` shape used by `@opencode/schema` 2.2.6:

- bridge text becomes OpenCode text content;
- bridge images become OpenCode file content with a `data:` URI, MIME type, and
  a stable file name;
- bridge `isError: true` becomes `metadata.isError: true`; and
- the plugin does not emit a top-level `isError`, because that is not a
  `Tool.Result` field.

For example, a bridge image is returned to OpenCode as:

```json
{
  "type": "file",
  "uri": "data:image/png;base64,<base64>",
  "mime": "image/png",
  "name": "xeloxy-screenshot-1.png"
}
```

Broker failures may use the stable XELOXY error envelope:

```json
{
  "ok": false,
  "code": "observation_required",
  "message": "Observe the target again before acting.",
  "next": "observe",
  "fresh_observation_required": true,
  "actions_replayed": false
}
```

The plugin returns that envelope as text content with
`metadata.isError: true`. Transport, configuration, malformed-response, and
authentication failures use safe plugin-level codes such as
`bridge_unavailable`, `bridge_invalid_response`,
`bridge_configuration_invalid`, and `bridge_unauthorized`; raw response bodies
and credentials are not disclosed.

## Trusted ancestry

The plugin performs at most four parent-edge lookups. It rejects a missing
session, an orphan, a cycle, malformed ids, and excessive ancestry rather than
truncating the chain and guessing a root. A root session has no
`parent_session_id`; its canonical root is its own trusted session id.

These are hints for bridge-side validation, not authority by themselves. The
bridge remains responsible for canonical-root validation, duplicate-binding
rejection, lease ownership, observation generation checks, and cleanup
certainty.

## Tests

Run the focused dependency-free tests with Node 22.18 or newer (or Bun):

```bash
cd "E:/Xeloxy Agent APP/plugins/xeloxy-computer"
npm test
# or
bun test test/plugin.test.ts
```

The tests cover:

- exactly seven registrations with exactly seven expected names;
- absence of model-selectable trusted scope, native identity, and credential
  fields in every public schema;
- recursive rejection of forbidden argument keys;
- singular-action normalization and strict per-tool validation;
- bounded root and parent scope resolution;
- exact loopback URL allowlisting;
- bearer authentication and the strict request envelope;
- OpenCode V2 text/file result adaptation and error metadata; and
- token redaction in successful and failed bridge responses.

## Integration assumptions

1. The sidecar loads an OpenCode V2-compatible server plugin from this package,
   targeting the `@opencode/schema` 2.2.6 tool-result contract.
2. The sidecar starts the OpenCode child with fresh bridge URL and token
   environment values for that launch.
3. A dedicated XELOXY bridge listens on the configured loopback URL and owns
   all broker/native-helper authority.
4. The bridge validates trusted scope independently and returns the response
   shape documented above.
5. This plugin does not restore a native lease, observation, receipt, or
   keyboard authority after a process exit.
