# Slack connector

XELOXY ships a **first-class Slack connector**. It is a native OAuth
integration: XELOXY runs Slack's OAuth 2.0 installation flow itself, stores
the resulting token in the Windows Credential Manager and calls Slack's Web
API directly.

It is **not** an MCP server. The UI labels the two paths separately, and the
data model carries the distinction (`ConnectorKind::NativeOAuth` versus
`ConnectorKind::McpServer`) so a generic MCP server card can never be
presented as a native Slack connector.

## What the connector can do

| Operation | Slack scope | Side effect | Approval |
| --- | --- | --- | --- |
| List channels | `channels:read` | no | no |
| Read channel history | `channels:history` | no | no |
| Read a thread | `channels:history` | no | no |
| Look up a member | `users:read` | no | no |
| Post a message | `chat:write` | **yes** | **required** |
| Upload a file | `files:write` | **yes** | **required** |

Three gates stand in front of every call:

1. **Scope gate** — Slack decides what the token can do. A missing scope is a
   hard error (`ScopeMissing`), never a silent downgrade.
2. **Permission gate** — XELOXY's least-privilege model decides whether the
   agent may use the connector at all. A denied `connector` capability blocks
   every operation.
3. **Approval gate** — posting a message or uploading a file always needs an
   explicit, one-shot user approval, even when the connector permission is
   already granted.

## Required Slack app configuration

Create an app at <https://api.slack.com/apps> (**From scratch** → *only* the
scopes you need).

### OAuth & Permissions

**Bot Token Scopes** — the minimum read-only set:

- `team:read`
- `channels:read`
- `channels:history`
- `users:read`

Optional, only if you want the matching capability:

- `groups:read`, `groups:history` — private channels
- `im:read`, `mpim:read` — direct messages
- `reactions:read` — emoji reactions
- `files:read` — shared files
- `chat:write` — posting messages (approval-gated)
- `files:write` — uploading files (approval-gated)

### OAuth redirect URL

Add exactly this redirect URL under **OAuth & Permissions → Redirect URLs**:

```
http://127.0.0.1:8080/api/connectors/slack/callback
```

The port must match the port XELOXY serves on. If you run XELOXY on another
port, add that URL too.

### Events (optional)

Event subscriptions are **off by default**. XELOXY does not subscribe to any
Slack event unless you explicitly enable it in the Slack app *and* the
connector is configured for it. The current connector is pull-based: it reads
channels, history and threads on demand.

### Token storage

The bot token is stored in the Windows Credential Manager under the target
name `XELOXY/connector/slack/<workspace-id>`. It is never written to disk,
never sent to the frontend and never logged. The Slack application client
secret is stored under `XELOXY/connector/slack/app`.

## Connecting

1. Open **Connectors** in the XELOXY sidebar (or click the Slack tile).
2. Enter the **Client ID**, **Client secret** and **Redirect URI**, then press
   **Save application**. The secret goes straight into the OS vault.
3. Press **Request access**. XELOXY builds the authorisation URL with the
   minimum scope set and opens it in your browser.
4. Approve the installation in Slack.
5. Paste the authorisation code back into XELOXY. The code is exchanged for a
   bot token, which is written to the vault.

The scope explanations are shown before you authorise anything, so the consent
screen is never a surprise.

## Disconnecting

**Disconnect** revokes the token at Slack first (`auth.revoke`) and then
deletes the local copy. If the revoke call fails, the local copy is still
removed and the response reports `revoked_at_slack: false` so the state is
never misreported.

## API surface

| Endpoint | Method | Purpose |
| --- | --- | --- |
| `/api/connectors` | GET | every connector with its kind, health, scopes and permission status |
| `/api/connectors/slack/scopes` | GET | the scope catalogue with descriptions and grant state |
| `/api/connectors/slack/configure` | POST | store the Slack application credentials in the vault |
| `/api/connectors/slack/authorize` | POST | build the authorisation URL and the scope explanations |
| `/api/connectors/slack/callback` | POST | exchange the code and store the token |
| `/api/connectors/slack/disconnect` | POST | revoke at Slack and delete locally |
| `/api/connectors/slack/channels` | GET | list the channels of the connected workspace |
| `/api/connectors/slack/message` | POST | post a message (requires `approved: true`) |

No endpoint ever returns a token.

## Testing

The connector is tested against a mock Slack service
(`crates/xeloxy-connectors/src/slack/mock.rs`) that implements the subset of
the Web API XELOXY uses, including the `invalid_auth` behaviour. The test
suite covers:

- the OAuth exchange against the mock, including a rejected code;
- listing channels, reading history and looking up a member;
- a missing scope blocking the operation *before* the network call;
- posting and uploading being refused without an approval and succeeding
  with one;
- a denied connector permission blocking every operation;
- an unauthenticated request being rejected by the service;
- revocation being recorded by the service;
- a token surviving a Windows Credential Manager round trip.

Run them with:

```powershell
cargo test -p xeloxy-connectors
```

No real Slack workspace and no real credentials are needed.

## The MCP path

XELOXY keeps generic MCP server support (`stdio`, Streamable HTTP and legacy
SSE). A Slack MCP server is **not** bundled: the directive only allows adding
one when a maintained, trusted server is available and its licence and
security have been reviewed. Until that review exists, the Slack integration
is the native OAuth path above.

MCP servers carry their own explicit configuration — transport, command,
environment, network policy and permissions — and a server that reaches the
network without an explicit policy is refused before it starts. See
`crates/xeloxy-mcp/src/permissions.rs`.
