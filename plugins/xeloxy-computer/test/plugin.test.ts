import assert from "node:assert/strict"
import { createServer } from "node:http"
import test from "node:test"

import {
  BRIDGE_TOKEN_ENV,
  BRIDGE_URL_ENV,
  BridgeError,
  createBridgeClient,
  parseBridgeUrl,
  type BridgeClient,
  type BridgeRequest,
} from "../src/bridge.ts"
import {
  createPlugin,
  resolveTrustedScope,
  type ToolRegistration,
} from "../src/index.ts"
import {
  FORBIDDEN_MODEL_KEYS,
  TOOL_DEFINITIONS,
  TOOL_NAMES,
} from "../src/tools.ts"
import {
  ValidationError,
  validateToolArguments,
} from "../src/validation.ts"

const EXPECTED_TOOL_NAMES = [
  "computer_discover",
  "computer_open",
  "computer_observe",
  "computer_act",
  "computer_zoom",
  "computer_status",
  "computer_close",
]

const normalizeKey = (key: string): string =>
  key.replace(/[^a-z0-9]/gi, "").toLowerCase()

function collectSchemaPropertyNames(schema: unknown): Set<string> {
  const names = new Set<string>()

  const visit = (node: unknown): void => {
    if (Array.isArray(node)) {
      for (const item of node) visit(item)
      return
    }
    if (typeof node !== "object" || node === null) return

    const record = node as Record<string, unknown>
    if (
      typeof record.properties === "object" &&
      record.properties !== null &&
      !Array.isArray(record.properties)
    ) {
      for (const key of Object.keys(record.properties)) names.add(key)
    }
    for (const value of Object.values(record)) visit(value)
  }

  visit(schema)
  return names
}

async function registerPlugin(
  bridge: BridgeClient,
  sessions: Record<string, { parentID?: string } | undefined> = {},
): Promise<{
  registered: ToolRegistration[]
  cleanup: () => Promise<void>
  wasDisposed: () => boolean
}> {
  const registered: ToolRegistration[] = []
  let disposed = false
  const context = {
    tool: {
      transform: async (callback: (editor: { add: (tool: ToolRegistration) => void }) => void) => {
        callback({
          add: (tool: ToolRegistration) => {
            registered.push(tool)
          },
        })
        return {
          dispose: async () => {
            disposed = true
          },
        }
      },
    },
    session: {
      get: async ({ sessionID }: { sessionID: string }) => sessions[sessionID],
    },
  }

  const plugin = createPlugin(bridge)
  const cleanup = await plugin.setup(context as never)
  return {
    registered,
    cleanup,
    wasDisposed: () => disposed,
  }
}

const successfulBridge: BridgeClient = {
  async call() {
    return {
      content: [{ type: "text", text: "ok" }],
    }
  },
}

test("registers exactly the seven XELOXY computer tools", async () => {
  const registration = await registerPlugin(successfulBridge)

  assert.equal(registration.registered.length, 7)
  assert.deepEqual(
    registration.registered.map((tool) => tool.name),
    EXPECTED_TOOL_NAMES,
  )
  assert.deepEqual([...TOOL_NAMES], EXPECTED_TOOL_NAMES)
  assert.equal(new Set(TOOL_NAMES).size, 7)
  assert.equal(TOOL_DEFINITIONS.length, 7)

  for (const tool of registration.registered) {
    assert.equal(tool.options.codemode, false)
  }

  await registration.cleanup()
  assert.equal(registration.wasDisposed(), true)
})

test("public schemas expose no trusted scope, native identity, or credential fields", () => {
  const forbidden = new Set(FORBIDDEN_MODEL_KEYS.map(normalizeKey))

  for (const definition of TOOL_DEFINITIONS) {
    const propertyNames = collectSchemaPropertyNames(definition.input)
    for (const property of propertyNames) {
      assert.equal(
        forbidden.has(normalizeKey(property)),
        false,
        `${definition.name} exposes forbidden property ${property}`,
      )
    }
  }

  const act = TOOL_DEFINITIONS.find((tool) => tool.name === "computer_act")
  assert.ok(act)
  const actProperties = collectSchemaPropertyNames(act.input)
  assert.equal(actProperties.has("observation_id"), true)
  assert.equal(forbidden.has(normalizeKey("observation_id")), false)
})

test("validates model arguments strictly and recursively", () => {
  assert.throws(
    () =>
      validateToolArguments("computer_act", {
        observation_id: "obs_1",
        action: { type: "click", x: 1, y: 2 },
        session_id: "ses_forged",
      }),
    (error: unknown) =>
      error instanceof ValidationError && /session_id/u.test(error.message),
  )

  assert.throws(
    () =>
      validateToolArguments("computer_act", {
        observation_id: "obs_1",
        actions: [
          {
            type: "type",
            text: "hello",
            secret: true,
          },
        ],
      }),
    (error: unknown) =>
      error instanceof ValidationError && /secret/u.test(error.message),
  )

  assert.throws(
    () => validateToolArguments("computer_discover", { unexpected: true }),
    (error: unknown) =>
      error instanceof ValidationError && /Unexpected argument/u.test(error.message),
  )

  assert.throws(
    () =>
      validateToolArguments("computer_act", {
        observation_id: "obs_1",
        action: { type: "click", x: 1, y: 2 },
        actions: [{ type: "wait", ms: 100 }],
      }),
    (error: unknown) =>
      error instanceof ValidationError && /exactly one/u.test(error.message),
  )
})

test("uses OpenCode V2 error metadata without a top-level isError field", async () => {
  const registration = await registerPlugin(successfulBridge)
  const discover = registration.registered.find(
    (tool) => tool.name === "computer_discover",
  )
  assert.ok(discover)

  const result = await discover.execute(
    { unexpected: true },
    {
      sessionID: "ses_root",
      signal: new AbortController().signal,
    },
  )

  assert.equal(result.metadata?.isError, true)
  assert.equal("isError" in result, false)
  assert.equal(result.content.length, 1)
  const part = result.content[0]
  assert.ok(part && part.type === "text")
  const envelope = JSON.parse(part.text) as Record<string, unknown>
  assert.equal(envelope.ok, false)
  assert.equal(envelope.code, "invalid_arguments")
})

test("normalizes one computer_act action to an actions array", () => {
  const normalized = validateToolArguments("computer_act", {
    observation_id: "obs_1",
    action: { type: "click", x: 10, y: 20 },
  })

  assert.deepEqual(normalized, {
    observation_id: "obs_1",
    actions: [{ type: "click", x: 10, y: 20 }],
  })
  assert.equal(Object.prototype.hasOwnProperty.call(normalized, "action"), false)
})

test("forwards trusted scope separately from model arguments", async () => {
  const requests: BridgeRequest[] = []
  const bridge: BridgeClient = {
    async call(request) {
      requests.push(request)
      return {
        content: [{ type: "text", text: "opened" }],
      }
    },
  }

  const registration = await registerPlugin(bridge, {
    ses_child: { parentID: "ses_root" },
    ses_root: {},
  })
  const open = registration.registered.find((tool) => tool.name === "computer_open")
  assert.ok(open)

  const result = await open.execute(
    {
      app_id: "notepad",
      purpose: "Inspect the prepared text",
    },
    {
      sessionID: "ses_child",
      signal: new AbortController().signal,
    },
  )

  assert.equal(result.metadata?.isError, undefined)
  assert.equal("isError" in result, false)
  assert.equal(requests.length, 1)
  assert.deepEqual(requests[0]?.arguments, {
    app_id: "notepad",
    purpose: "Inspect the prepared text",
  })
  assert.deepEqual(requests[0]?.trusted_scope, {
    session_id: "ses_child",
    canonical_root_session_id: "ses_root",
    parent_session_id: "ses_root",
  })
  assert.equal(JSON.stringify(requests[0]?.arguments).includes("ses_"), false)
})

test("resolves bounded trusted ancestry and rejects cycles or excessive depth", async () => {
  const root = await resolveTrustedScope(
    {
      async get() {
        return {}
      },
    },
    "ses_root",
  )
  assert.deepEqual(root, {
    session_id: "ses_root",
    canonical_root_session_id: "ses_root",
  })

  const child = await resolveTrustedScope(
    {
      async get({ sessionID }) {
        if (sessionID === "ses_child") return { parentID: "ses_root" }
        if (sessionID === "ses_root") return {}
        return undefined
      },
    },
    "ses_child",
  )
  assert.deepEqual(child, {
    session_id: "ses_child",
    canonical_root_session_id: "ses_root",
    parent_session_id: "ses_root",
  })

  await assert.rejects(
    () =>
      resolveTrustedScope(
        {
          async get({ sessionID }) {
            if (sessionID === "ses_a") return { parentID: "ses_b" }
            if (sessionID === "ses_b") return { parentID: "ses_a" }
            return {}
          },
        },
        "ses_a",
      ),
    (error: unknown) =>
      error instanceof Error && /cycle/u.test(error.message),
  )

  const deepSessions: Record<string, { parentID?: string }> = {}
  for (let index = 0; index < 6; index += 1) {
    deepSessions[`ses_${index}`] = { parentID: `ses_${index + 1}` }
  }
  await assert.rejects(
    () =>
      resolveTrustedScope(
        {
          async get({ sessionID }) {
            return deepSessions[sessionID]
          },
        },
        "ses_0",
      ),
    (error: unknown) =>
      error instanceof Error && /depth/u.test(error.message),
  )
})

test("allows only the exact loopback bridge URL forms", () => {
  assert.equal(
    parseBridgeUrl("http://127.0.0.1:43127/v1/computer/calls").hostname,
    "127.0.0.1",
  )
  assert.equal(
    parseBridgeUrl("http://[::1]:43127/v1/computer/calls").hostname,
    "[::1]",
  )

  for (const invalid of [
    "http://localhost:43127/v1/computer/calls",
    "https://127.0.0.1:43127/v1/computer/calls",
    "http://example.com:43127/v1/computer/calls",
    "http://127.0.0.1/v1/computer/calls",
    "http://127.0.0.1:43127/v1/computer/other",
    "http://127.0.0.1:43127/v1/computer/calls?redirect=evil",
    "http://user:pass@127.0.0.1:43127/v1/computer/calls",
  ]) {
    assert.throws(
      () => parseBridgeUrl(invalid),
      (error: unknown) =>
        error instanceof BridgeError && error.code === "bridge_configuration_invalid",
    )
  }
})

test("authenticates the strict envelope and redacts the bearer token", async () => {
  const token = "xeloxy_test_token_abc123"
  const observed: {
    authorization?: string
    body?: Record<string, unknown>
  } = {}
  let mode:
    | "success"
    | "image"
    | "bridge-error-result"
    | "broker-error"
    | "code-token" = "success"

  const server = createServer(async (request, response) => {
    const chunks: Buffer[] = []
    for await (const chunk of request) chunks.push(Buffer.from(chunk))
    const body = JSON.parse(Buffer.concat(chunks).toString("utf8")) as Record<
      string,
      unknown
    >
    observed.authorization = request.headers.authorization
    observed.body = body

    if (mode === "image") {
      response.writeHead(200, { "Content-Type": "application/json" })
      response.end(
        JSON.stringify({
          content: [
            { type: "image", data: "AA==", mimeType: "image/png" },
          ],
          isError: false,
        }),
      )
      return
    }

    if (mode === "bridge-error-result") {
      response.writeHead(200, { "Content-Type": "application/json" })
      response.end(
        JSON.stringify({
          content: [{ type: "text", text: "operation rejected" }],
          isError: true,
        }),
      )
      return
    }

    if (mode === "broker-error") {
      response.writeHead(400, { "Content-Type": "application/json" })
      response.end(
        JSON.stringify({
          ok: false,
          code: "invalid_arguments",
          message: `rejected ${token}`,
          next: token,
        }),
      )
      return
    }

    if (mode === "code-token") {
      response.writeHead(400, { "Content-Type": "application/json" })
      response.end(
        JSON.stringify({
          ok: false,
          code: token,
          message: "rejected",
        }),
      )
      return
    }

    response.writeHead(200, { "Content-Type": "application/json" })
    response.end(
      JSON.stringify({
        content: [{ type: "text", text: `accepted ${token}` }],
        isError: false,
      }),
    )
  })

  await new Promise<void>((resolve) => {
    server.listen(0, "127.0.0.1", resolve)
  })

  const previousUrl = process.env[BRIDGE_URL_ENV]
  const previousToken = process.env[BRIDGE_TOKEN_ENV]

  try {
    const address = server.address()
    assert.ok(address && typeof address === "object")
    process.env[BRIDGE_URL_ENV] = `http://127.0.0.1:${address.port}/v1/computer/calls`
    process.env[BRIDGE_TOKEN_ENV] = token
    const client = createBridgeClient()

    const result = await client.call(
      {
        operation: "computer_discover",
        arguments: {},
        trusted_scope: {
          session_id: "ses_root",
          canonical_root_session_id: "ses_root",
        },
      },
      new AbortController().signal,
    )

    assert.equal(observed.authorization, `Bearer ${token}`)
    assert.deepEqual(Object.keys(observed.body ?? {}).sort(), [
      "arguments",
      "operation",
      "protocol",
      "trusted_scope",
    ])
    assert.equal(observed.body?.protocol, "xeloxy.computer-use/1")
    assert.equal(observed.body?.operation, "computer_discover")
    assert.deepEqual(observed.body?.arguments, {})
    assert.deepEqual(observed.body?.trusted_scope, {
      session_id: "ses_root",
      canonical_root_session_id: "ses_root",
    })

    const output = JSON.stringify(result)
    assert.equal(output.includes(token), false)
    assert.match(output, /\[REDACTED\]/u)

    mode = "image"
    const imageResult = await client.call(
      {
        operation: "computer_observe",
        arguments: { include_image: true },
        trusted_scope: {
          session_id: "ses_root",
          canonical_root_session_id: "ses_root",
        },
      },
      new AbortController().signal,
    )
    assert.deepEqual(imageResult.content, [
      {
        type: "file",
        uri: "data:image/png;base64,AA==",
        mime: "image/png",
        name: "xeloxy-screenshot-1.png",
      },
    ])
    assert.equal(imageResult.metadata?.isError, undefined)
    assert.equal("isError" in imageResult, false)

    mode = "bridge-error-result"
    const bridgeErrorResult = await client.call(
      {
        operation: "computer_discover",
        arguments: {},
        trusted_scope: {
          session_id: "ses_root",
          canonical_root_session_id: "ses_root",
        },
      },
      new AbortController().signal,
    )
    assert.deepEqual(bridgeErrorResult.metadata, { isError: true })
    assert.equal("isError" in bridgeErrorResult, false)

    mode = "broker-error"
    await assert.rejects(
      () =>
        client.call(
          {
            operation: "computer_discover",
            arguments: {},
            trusted_scope: {
              session_id: "ses_root",
              canonical_root_session_id: "ses_root",
            },
          },
          new AbortController().signal,
        ),
      (error: unknown) => {
        assert.ok(error instanceof BridgeError)
        assert.equal(error.code, "invalid_arguments")
        assert.equal(error.message.includes(token), false)
        assert.equal(JSON.stringify(error.details).includes(token), false)
        assert.match(error.message, /\[REDACTED\]/u)
        return true
      },
    )

    mode = "code-token"
    await assert.rejects(
      () =>
        client.call(
          {
            operation: "computer_discover",
            arguments: {},
            trusted_scope: {
              session_id: "ses_root",
              canonical_root_session_id: "ses_root",
            },
          },
          new AbortController().signal,
        ),
      (error: unknown) => {
        assert.ok(error instanceof BridgeError)
        assert.equal(error.code, "bridge_request_failed")
        assert.equal(JSON.stringify(error).includes(token), false)
        return true
      },
    )
  } finally {
    if (previousUrl === undefined) delete process.env[BRIDGE_URL_ENV]
    else process.env[BRIDGE_URL_ENV] = previousUrl
    if (previousToken === undefined) delete process.env[BRIDGE_TOKEN_ENV]
    else process.env[BRIDGE_TOKEN_ENV] = previousToken

    await new Promise<void>((resolve, reject) => {
      server.close((error) => (error ? reject(error) : resolve()))
    })
  }
})
