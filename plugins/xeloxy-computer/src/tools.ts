export const TOOL_NAMES = [
  "computer_discover",
  "computer_open",
  "computer_observe",
  "computer_act",
  "computer_zoom",
  "computer_status",
  "computer_close",
] as const

export type ToolName = (typeof TOOL_NAMES)[number]

export type JsonSchema = Readonly<Record<string, unknown>>

export interface ToolDefinition {
  readonly name: ToolName
  readonly description: string
  readonly input: JsonSchema
}

/**
 * Model input must never carry authority or bridge credentials. Observation ids
 * are intentionally not in this list: they are one-use, model-visible fencing
 * capabilities returned by the broker, not ownership or native-session ids.
 */
export const FORBIDDEN_MODEL_KEYS = Object.freeze([
  "session",
  "session_id",
  "sessionID",
  "sessionId",
  "root",
  "root_id",
  "rootId",
  "root_session_id",
  "rootSessionID",
  "parent",
  "parent_id",
  "parentId",
  "parent_session_id",
  "parentSessionID",
  "canonical_root_session_id",
  "canonicalRootSessionID",
  "chat",
  "chat_id",
  "chatId",
  "native",
  "native_session_id",
  "nativeSessionID",
  "native_id",
  "nativeID",
  "native_window_id",
  "nativeWindowID",
  "request",
  "request_id",
  "requestId",
  "receipt",
  "receipt_id",
  "receiptId",
  "grant",
  "grant_id",
  "grantId",
  "lease",
  "lease_id",
  "leaseId",
  "hwnd",
  "pid",
  "process_start_time",
  "processStartTime",
  "window_id",
  "windowId",
  "bridge_url",
  "bridgeUrl",
  "token",
  "access_token",
  "accessToken",
  "refresh_token",
  "refreshToken",
  "authorization",
  "Authorization",
  "password",
  "secret",
  "credential",
  "credentials",
  "bearer",
  "api_key",
  "apiKey",
  "client_secret",
  "clientSecret",
  "cookie",
  "set_cookie",
  "setCookie",
] as const)

const observationId = {
  type: "string",
  minLength: 1,
  maxLength: 256,
  pattern: "^[A-Za-z0-9_-]+$",
  description: "The one-use observation capability returned by the most recent computer_observe call.",
} as const

const point = {
  type: "object",
  properties: {
    x: { type: "integer", minimum: 0, maximum: 100_000 },
    y: { type: "integer", minimum: 0, maximum: 100_000 },
  },
  required: ["x", "y"],
  additionalProperties: false,
} as const

const coordinateAction = (type: string) => ({
  type: "object",
  properties: {
    type: { const: type },
    x: { type: "integer", minimum: 0, maximum: 100_000 },
    y: { type: "integer", minimum: 0, maximum: 100_000 },
  },
  required: ["type", "x", "y"],
  additionalProperties: false,
})

const actionSchema = {
  oneOf: [
    coordinateAction("move"),
    coordinateAction("click"),
    coordinateAction("double_click"),
    coordinateAction("triple_click"),
    coordinateAction("right_click"),
    {
      type: "object",
      properties: {
        type: { const: "scroll" },
        x: { type: "integer", minimum: 0, maximum: 100_000 },
        y: { type: "integer", minimum: 0, maximum: 100_000 },
        delta_x: { type: "integer", minimum: -1_200, maximum: 1_200 },
        delta_y: { type: "integer", minimum: -1_200, maximum: 1_200 },
      },
      required: ["type", "x", "y", "delta_x", "delta_y"],
      additionalProperties: false,
    },
    {
      type: "object",
      properties: {
        type: { const: "drag" },
        path: { type: "array", minItems: 2, maxItems: 256, items: point },
        smooth: { type: "boolean" },
      },
      required: ["type", "path"],
      additionalProperties: false,
    },
    {
      type: "object",
      properties: {
        type: { const: "type" },
        text: { type: "string", minLength: 1, maxLength: 8_000 },
      },
      required: ["type", "text"],
      additionalProperties: false,
    },
    {
      type: "object",
      properties: {
        type: { const: "key" },
        key: { type: "string", minLength: 1, maxLength: 16 },
      },
      required: ["type", "key"],
      additionalProperties: false,
    },
    {
      type: "object",
      properties: {
        type: { const: "wait" },
        ms: { type: "integer", minimum: 50, maximum: 3_000 },
      },
      required: ["type", "ms"],
      additionalProperties: false,
    },
  ],
} as const

const emptyInput = {
  type: "object",
  properties: {},
  additionalProperties: false,
} as const

export const TOOL_DEFINITIONS: readonly ToolDefinition[] = [
  {
    name: "computer_discover",
    description:
      "List the XELOXY-controlled apps and computers available to the current conversation. This reads readiness only and selects no conversation, native session, or credential.",
    input: emptyInput,
  },
  {
    name: "computer_open",
    description:
      "Open or select an app for the current conversation's trusted XELOXY computer scope. app_id is a public app identifier, never a native session id. Name the finished result in purpose. The bridge chooses the lease and native identity.",
    input: {
      type: "object",
      properties: {
        app_id: { type: "string", minLength: 1, maxLength: 256 },
        purpose: { type: "string", minLength: 1, maxLength: 500 },
        screenshot: { type: "boolean" },
      },
      required: ["app_id", "purpose"],
      additionalProperties: false,
    },
  },
  {
    name: "computer_observe",
    description:
      "Observe the current conversation's active XELOXY computer window. Returns a fresh one-use observation capability and, when useful, a screenshot. Observe again after takeover, expiry, movement, or any action.",
    input: {
      type: "object",
      properties: {
        include_image: { type: "boolean" },
        elements: { type: "string", enum: ["interactive", "all", "none"] },
        menus: { type: "boolean" },
      },
      additionalProperties: false,
    },
  },
  {
    name: "computer_act",
    description:
      "Act on the current conversation's active XELOXY computer window using the most recent observation_id. Send one action or a predictable batch of at most eight actions. Coordinate input is fenced to that observation; never retry an uncertain action.",
    input: {
      type: "object",
      properties: {
        observation_id: observationId,
        action: actionSchema,
        actions: { type: "array", minItems: 1, maxItems: 8, items: actionSchema },
        intent: { type: "string", minLength: 1, maxLength: 120 },
        screenshot: { type: "boolean" },
        pacing: { type: "string", enum: ["fast", "wait", "wait_retry"] },
        retry_ms: { type: "integer", minimum: 100, maximum: 5_000 },
      },
      required: ["observation_id"],
      additionalProperties: false,
      oneOf: [
        { required: ["action"], not: { required: ["actions"] } },
        { required: ["actions"], not: { required: ["action"] } },
      ],
    },
  },
  {
    name: "computer_zoom",
    description:
      "Read a rectangular region of the observation identified by observation_id at full display resolution. This is read-only and does not unlock input.",
    input: {
      type: "object",
      properties: {
        observation_id: observationId,
        x: { type: "integer", minimum: 0, maximum: 100_000 },
        y: { type: "integer", minimum: 0, maximum: 100_000 },
        width: { type: "integer", minimum: 8, maximum: 100_000 },
        height: { type: "integer", minimum: 8, maximum: 100_000 },
      },
      required: ["observation_id", "x", "y", "width", "height"],
      additionalProperties: false,
    },
  },
  {
    name: "computer_status",
    description:
      "Read the status of the current conversation's active XELOXY computer lease, including readiness, pause state, and cleanup uncertainty. This call cannot resume a human takeover.",
    input: emptyInput,
  },
  {
    name: "computer_close",
    description:
      "Close the current conversation's active XELOXY computer lease and confirm cleanup. This call cannot select another conversation's lease.",
    input: emptyInput,
  },
]
