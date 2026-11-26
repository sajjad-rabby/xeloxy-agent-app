import {
  TOOL_NAMES,
  type ToolName,
} from "./tools.ts"
import {
  ValidationError,
  validateToolArguments,
} from "./validation.ts"

export const BRIDGE_PROTOCOL = "xeloxy.computer-use/1" as const
export const BRIDGE_URL_ENV = "XELOXY_COMPUTER_BRIDGE_URL" as const
export const BRIDGE_TOKEN_ENV = "XELOXY_COMPUTER_BRIDGE_TOKEN" as const
export const BRIDGE_CALLS_PATH = "/v1/computer/calls" as const

const MAX_RESPONSE_BYTES = 64 * 1024 * 1024
const MAX_TEXT_LENGTH = 8 * 1024 * 1024
const MAX_IMAGE_LENGTH = 64 * 1024 * 1024
const MAX_CONTENT_PARTS = 64

type BridgeEnvironment = Readonly<Record<string, string | undefined>>

export interface TrustedScope {
  readonly session_id: string
  readonly canonical_root_session_id: string
  readonly parent_session_id?: string
}

export interface BridgeRequest {
  readonly operation: ToolName
  readonly arguments: Readonly<Record<string, unknown>>
  readonly trusted_scope: TrustedScope
}

export interface BridgeRequestEnvelope {
  readonly protocol: typeof BRIDGE_PROTOCOL
  readonly operation: ToolName
  readonly trusted_scope: TrustedScope
  readonly arguments: Readonly<Record<string, unknown>>
}

/** The bridge keeps images in its own compact wire format. */
export type BridgeContentPart =
  | { readonly type: "text"; readonly text: string }
  | { readonly type: "image"; readonly data: string; readonly mimeType: string }

/** OpenCode V2 tool content is text or a file, not an image part. */
export type ToolContent =
  | { readonly type: "text"; readonly text: string }
  | {
      readonly type: "file"
      readonly uri: string
      readonly mime: string
      readonly name?: string
    }

/**
 * Structural subset of OpenCode V2 Tool.Result. The plugin does not add a
 * top-level isError field; error state is carried in metadata.
 */
export interface ToolResult {
  readonly content: readonly ToolContent[]
  readonly metadata?: Record<string, unknown>
}

export interface BridgeErrorDetails {
  readonly next?: string
  readonly fresh_observation_required?: boolean
  readonly actions_replayed?: boolean
  readonly may_have_acted?: boolean
}

export class BridgeError extends Error {
  readonly code: string
  readonly details: BridgeErrorDetails

  constructor(code: string, message: string, details: BridgeErrorDetails = {}) {
    super(message)
    this.name = "BridgeError"
    this.code = code
    this.details = details
  }
}

export interface BridgeClient {
  call(request: BridgeRequest, signal: AbortSignal): Promise<ToolResult>
}

interface BridgeConfig {
  readonly url: URL
  readonly token: string
}

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === "object" && value !== null && !Array.isArray(value)

const runtimeEnvironment = (): BridgeEnvironment => {
  const runtime = (
    globalThis as typeof globalThis & {
      process?: { readonly env?: BridgeEnvironment }
    }
  ).process
  return runtime?.env ?? {}
}

const redactToken = (value: string, token: string): string =>
  token ? value.split(token).join("[REDACTED]") : value

function validScopeId(value: unknown): value is string {
  return (
    typeof value === "string" &&
    value.length > 0 &&
    value.length <= 256 &&
    !/[\u0000-\u001f\u007f]/u.test(value)
  )
}

export function validateTrustedScope(scope: TrustedScope): TrustedScope {
  if (!isRecord(scope)) {
    throw new BridgeError("invalid_arguments", "Trusted scope must be an object.")
  }

  const allowed = new Set([
    "session_id",
    "canonical_root_session_id",
    "parent_session_id",
  ])
  for (const key of Object.keys(scope)) {
    if (!allowed.has(key)) {
      throw new BridgeError("invalid_arguments", `Unexpected trusted scope field "${key}".`)
    }
  }

  if (!validScopeId(scope.session_id)) {
    throw new BridgeError("invalid_arguments", "Trusted scope has an invalid session id.")
  }
  if (!validScopeId(scope.canonical_root_session_id)) {
    throw new BridgeError("invalid_arguments", "Trusted scope has an invalid canonical root id.")
  }

  const parent = scope.parent_session_id
  if (parent !== undefined && !validScopeId(parent)) {
    throw new BridgeError("invalid_arguments", "Trusted scope has an invalid parent session id.")
  }
  if (parent !== undefined && parent === scope.session_id) {
    throw new BridgeError("invalid_arguments", "Trusted scope has an invalid parent session id.")
  }
  if (parent === undefined && scope.canonical_root_session_id !== scope.session_id) {
    throw new BridgeError(
      "invalid_arguments",
      "A root trusted scope must use the requesting session as its canonical root.",
    )
  }
  if (
    parent !== undefined &&
    scope.canonical_root_session_id === scope.session_id
  ) {
    throw new BridgeError(
      "invalid_arguments",
      "A child trusted scope must not use the requesting session as its canonical root.",
    )
  }

  return {
    session_id: scope.session_id,
    canonical_root_session_id: scope.canonical_root_session_id,
    ...(parent === undefined ? {} : { parent_session_id: parent }),
  }
}

/**
 * Only an explicit loopback HTTP endpoint with the exact calls path is
 * accepted. The regex intentionally rejects localhost aliases, HTTPS, remote
 * hosts, credentials, redirects, query strings, and alternate paths.
 */
export function parseBridgeUrl(raw: unknown): URL {
  if (typeof raw !== "string" || raw.length === 0) {
    throw new BridgeError(
      "bridge_configuration_invalid",
      `${BRIDGE_URL_ENV} is missing or invalid.`,
    )
  }

  const match = /^http:\/\/(127\.0\.0\.1|\[::1\]):([1-9][0-9]{0,4})\/v1\/computer\/calls$/u.exec(
    raw,
  )
  if (!match) {
    throw new BridgeError(
      "bridge_configuration_invalid",
      `${BRIDGE_URL_ENV} must be an explicit HTTP loopback URL ending in ${BRIDGE_CALLS_PATH}.`,
    )
  }

  const port = Number(match[2])
  if (!Number.isInteger(port) || port < 1 || port > 65_535) {
    throw new BridgeError(
      "bridge_configuration_invalid",
      `${BRIDGE_URL_ENV} has an invalid port.`,
    )
  }

  try {
    const url = new URL(raw)
    if (
      url.username !== "" ||
      url.password !== "" ||
      url.search !== "" ||
      url.hash !== ""
    ) {
      throw new Error("Unexpected URL components")
    }
    return url
  } catch {
    throw new BridgeError(
      "bridge_configuration_invalid",
      `${BRIDGE_URL_ENV} must be an explicit HTTP loopback URL ending in ${BRIDGE_CALLS_PATH}.`,
    )
  }
}

function readBridgeToken(raw: unknown): string {
  if (
    typeof raw !== "string" ||
    raw.length === 0 ||
    raw.length > 4_096 ||
    !/^[A-Za-z0-9\-._~+/]+=*$/u.test(raw)
  ) {
    throw new BridgeError(
      "bridge_configuration_invalid",
      `${BRIDGE_TOKEN_ENV} is missing or invalid.`,
    )
  }
  return raw
}

function readBridgeConfig(env: BridgeEnvironment): BridgeConfig {
  return {
    url: parseBridgeUrl(env[BRIDGE_URL_ENV]),
    token: readBridgeToken(env[BRIDGE_TOKEN_ENV]),
  }
}

export function buildRequestEnvelope(request: BridgeRequest): BridgeRequestEnvelope {
  if (!TOOL_NAMES.includes(request.operation)) {
    throw new BridgeError("invalid_arguments", `Unknown computer operation "${request.operation}".`)
  }

  let normalizedArguments: Record<string, unknown>
  try {
    normalizedArguments = validateToolArguments(request.operation, request.arguments)
  } catch (error) {
    if (error instanceof ValidationError) {
      throw new BridgeError("invalid_arguments", error.message)
    }
    throw error
  }

  const trustedScope = validateTrustedScope(request.trusted_scope)
  return {
    protocol: BRIDGE_PROTOCOL,
    operation: request.operation,
    trusted_scope: trustedScope,
    arguments: normalizedArguments,
  }
}

function parseErrorDetails(
  raw: Record<string, unknown>,
  token: string,
): BridgeErrorDetails {
  const details: {
    next?: string
    fresh_observation_required?: boolean
    actions_replayed?: boolean
    may_have_acted?: boolean
  } = {}

  if (
    typeof raw.next === "string" &&
    raw.next.length <= 80 &&
    !raw.next.includes(token)
  ) {
    details.next = raw.next
  }
  if (typeof raw.fresh_observation_required === "boolean") {
    details.fresh_observation_required = raw.fresh_observation_required
  }
  if (typeof raw.actions_replayed === "boolean") {
    details.actions_replayed = raw.actions_replayed
  }
  if (typeof raw.may_have_acted === "boolean") {
    details.may_have_acted = raw.may_have_acted
  }
  return details
}

function errorFromPayload(
  raw: unknown,
  token: string,
  fallbackCode: string,
  fallbackMessage: string,
): BridgeError {
  if (!isRecord(raw)) {
    return new BridgeError(fallbackCode, fallbackMessage)
  }

  let candidate = raw
  if (
    isRecord(raw.error) &&
    typeof raw.error.code === "string" &&
    typeof raw.error.message === "string"
  ) {
    candidate = raw.error
  }

  if (candidate.ok !== false && !("code" in candidate)) {
    return new BridgeError(fallbackCode, fallbackMessage)
  }

  const code =
    typeof candidate.code === "string" &&
    !candidate.code.includes(token) &&
    /^[a-z][a-z0-9_]{0,63}$/u.test(candidate.code)
      ? candidate.code
      : fallbackCode
  const message =
    typeof candidate.message === "string" && candidate.message.length > 0
      ? redactToken(candidate.message.slice(0, 2_000), token)
      : fallbackMessage

  return new BridgeError(code, message, parseErrorDetails(candidate, token))
}

function parseBridgeResult(raw: unknown, token: string): ToolResult {
  if (!isRecord(raw)) {
    throw new BridgeError(
      "bridge_invalid_response",
      "The XELOXY computer bridge returned an invalid response.",
    )
  }

  const allowed = new Set(["content", "isError"])
  for (const key of Object.keys(raw)) {
    if (!allowed.has(key)) {
      throw new BridgeError(
        "bridge_invalid_response",
        "The XELOXY computer bridge returned an invalid response.",
      )
    }
  }

  if (
    !Array.isArray(raw.content) ||
    raw.content.length < 1 ||
    raw.content.length > MAX_CONTENT_PARTS
  ) {
    throw new BridgeError(
      "bridge_invalid_response",
      "The XELOXY computer bridge returned an invalid response.",
    )
  }
  if (raw.isError !== undefined && typeof raw.isError !== "boolean") {
    throw new BridgeError(
      "bridge_invalid_response",
      "The XELOXY computer bridge returned an invalid response.",
    )
  }

  const content: ToolContent[] = []
  for (const [index, part] of raw.content.entries()) {
    if (!isRecord(part)) {
      throw new BridgeError(
        "bridge_invalid_response",
        "The XELOXY computer bridge returned an invalid response.",
      )
    }

    if (part.type === "text") {
      const allowedTextKeys = new Set(["type", "text"])
      if (
        Object.keys(part).some((key) => !allowedTextKeys.has(key)) ||
        typeof part.text !== "string" ||
        part.text.length > MAX_TEXT_LENGTH
      ) {
        throw new BridgeError(
          "bridge_invalid_response",
          "The XELOXY computer bridge returned an invalid response.",
        )
      }
      content.push({
        type: "text",
        text: redactToken(part.text, token),
      })
      continue
    }

    if (part.type === "image") {
      const allowedImageKeys = new Set(["type", "data", "mimeType"])
      if (
        Object.keys(part).some((key) => !allowedImageKeys.has(key)) ||
        typeof part.data !== "string" ||
        part.data.length === 0 ||
        part.data.length > MAX_IMAGE_LENGTH ||
        part.data.includes(token) ||
        !/^[A-Za-z0-9+/]+={0,2}$/u.test(part.data) ||
        typeof part.mimeType !== "string" ||
        !/^image\/(?:png|jpeg|webp|gif)$/u.test(part.mimeType)
      ) {
        throw new BridgeError(
          "bridge_invalid_response",
          "The XELOXY computer bridge returned an invalid response.",
        )
      }

      const extension =
        part.mimeType === "image/jpeg"
          ? "jpg"
          : part.mimeType === "image/png"
            ? "png"
            : part.mimeType === "image/webp"
              ? "webp"
              : "gif"
      content.push({
        type: "file",
        uri: `data:${part.mimeType};base64,${part.data}`,
        mime: part.mimeType,
        name: `xeloxy-screenshot-${index + 1}.${extension}`,
      })
      continue
    }

    throw new BridgeError(
      "bridge_invalid_response",
      "The XELOXY computer bridge returned an invalid response.",
    )
  }

  return {
    content,
    ...(raw.isError === true ? { metadata: { isError: true } } : {}),
  }
}

function abortError(signal: AbortSignal): unknown {
  return signal.reason ?? new DOMException("The operation was aborted.", "AbortError")
}

export function createBridgeClient(): BridgeClient {
  return {
    async call(request: BridgeRequest, signal: AbortSignal): Promise<ToolResult> {
      if (signal.aborted) throw abortError(signal)

      const config = readBridgeConfig(runtimeEnvironment())
      const envelope = buildRequestEnvelope(request)
      const performFetch = globalThis.fetch
      if (typeof performFetch !== "function") {
        throw new BridgeError(
          "bridge_unavailable",
          "The XELOXY computer bridge client is unavailable.",
        )
      }

      let response: Response
      try {
        response = await performFetch(config.url, {
          method: "POST",
          redirect: "error",
          signal,
          headers: {
            Authorization: `Bearer ${config.token}`,
            "Content-Type": "application/json",
            Accept: "application/json",
          },
          body: JSON.stringify(envelope),
        })
      } catch (error) {
        if (signal.aborted) throw abortError(signal)
        throw new BridgeError(
          "bridge_unavailable",
          "The XELOXY computer bridge is unavailable.",
        )
      }

      const declaredLength = Number(response.headers.get("content-length") ?? "0")
      if (Number.isFinite(declaredLength) && declaredLength > MAX_RESPONSE_BYTES) {
        throw new BridgeError(
          "bridge_invalid_response",
          "The XELOXY computer bridge response is too large.",
        )
      }

      let responseText: string
      try {
        responseText = await response.text()
      } catch (error) {
        if (signal.aborted) throw abortError(signal)
        throw new BridgeError(
          "bridge_invalid_response",
          "The XELOXY computer bridge returned an unreadable response.",
        )
      }
      if (responseText.length > MAX_RESPONSE_BYTES) {
        throw new BridgeError(
          "bridge_invalid_response",
          "The XELOXY computer bridge response is too large.",
        )
      }

      let raw: unknown
      try {
        raw = JSON.parse(responseText)
      } catch {
        if (!response.ok) {
          const fallback =
            response.status === 401 || response.status === 403
              ? {
                  code: "bridge_unauthorized",
                  message: "The XELOXY computer bridge rejected this plugin's credentials.",
                }
              : {
                  code: "bridge_request_failed",
                  message: `The XELOXY computer bridge request failed (${response.status}).`,
                }
          throw new BridgeError(fallback.code, fallback.message)
        }
        throw new BridgeError(
          "bridge_invalid_response",
          "The XELOXY computer bridge returned invalid JSON.",
        )
      }

      if (!response.ok) {
        const fallback =
          response.status === 401 || response.status === 403
            ? {
                code: "bridge_unauthorized",
                message: "The XELOXY computer bridge rejected this plugin's credentials.",
              }
            : {
                code: "bridge_request_failed",
                message: `The XELOXY computer bridge request failed (${response.status}).`,
              }
        throw errorFromPayload(
          raw,
          config.token,
          fallback.code,
          fallback.message,
        )
      }

      if (isRecord(raw) && raw.ok === false) {
        throw errorFromPayload(
          raw,
          config.token,
          "bridge_request_failed",
          "The XELOXY computer bridge request failed.",
        )
      }

      return parseBridgeResult(raw, config.token)
    },
  }
}
