import {
  BridgeError,
  createBridgeClient,
  type BridgeClient,
  type BridgeErrorDetails,
  type ToolResult,
} from "./bridge.ts"
import {
  TOOL_DEFINITIONS,
  type JsonSchema,
  type ToolName,
} from "./tools.ts"
import {
  ValidationError,
  validateToolArguments,
} from "./validation.ts"

export const PLUGIN_ID = "xeloxy.computer" as const
export const MAX_ANCESTRY_DEPTH = 4 as const

export interface ToolCall {
  readonly sessionID: string
  readonly signal: AbortSignal
}

export interface SessionInfoLike {
  readonly parentID?: string
}

export interface SessionReader {
  get(input: { readonly sessionID: string }): Promise<SessionInfoLike | undefined>
}

export interface ToolRegistration {
  readonly name: ToolName
  readonly description: string
  readonly input: JsonSchema
  readonly options: { readonly codemode: boolean }
  execute(input: unknown, call: ToolCall): Promise<ToolResult>
}

export interface ToolEditor {
  add(tool: ToolRegistration): void
}

export interface Registration {
  dispose(): Promise<void>
}

export interface PluginContext {
  readonly tool: {
    transform(
      callback: (editor: ToolEditor) => void,
    ): Promise<Registration>
  }
  readonly session: SessionReader
}

export interface Plugin {
  readonly id: string
  setup(context: PluginContext): Promise<() => Promise<void>>
}

export class ScopeError extends Error {
  readonly code: string

  constructor(code: string, message: string) {
    super(message)
    this.name = "ScopeError"
    this.code = code
  }
}

const validSessionId = (value: unknown): value is string =>
  typeof value === "string" &&
  value.length > 0 &&
  value.length <= 256 &&
  !/[\u0000-\u001f\u007f]/u.test(value)

const abortReason = (signal: AbortSignal): unknown =>
  signal.reason ?? new DOMException("The operation was aborted.", "AbortError")

const throwIfAborted = (signal: AbortSignal): void => {
  if (signal.aborted) throw abortReason(signal)
}

/**
 * Resolve a bounded parent ancestry using trusted OpenCode session state.
 * The resulting scope is a bridge hint, not proof of authority: the bridge
 * must independently validate it against XELOXY's persisted binding.
 */
export async function resolveTrustedScope(
  session: SessionReader,
  sessionID: string,
): Promise<{
  session_id: string
  canonical_root_session_id: string
  parent_session_id?: string
}> {
  if (!validSessionId(sessionID)) {
    throw new ScopeError(
      "missing_session",
      "This computer call needs a requesting conversation.",
    )
  }
  if (!session || typeof session.get !== "function") {
    throw new ScopeError(
      "missing_session",
      "This computer call needs trusted conversation state.",
    )
  }

  const visited = new Set<string>([sessionID])
  let current = sessionID
  let canonicalRoot = sessionID
  let parent: string | undefined

  for (let depth = 0; depth <= MAX_ANCESTRY_DEPTH; depth += 1) {
    let info: SessionInfoLike | undefined
    try {
      info = await session.get({ sessionID: current })
    } catch {
      throw new ScopeError(
        "session_unknown",
        "The requesting conversation could not be verified.",
      )
    }

    if (!info) {
      throw new ScopeError(
        "session_unknown",
        "The requesting conversation could not be verified.",
      )
    }

    const candidate = info.parentID
    if (candidate === undefined || candidate === null || candidate === "") break
    if (!validSessionId(candidate)) {
      throw new ScopeError(
        "session_unknown",
        "The requesting conversation ancestry is invalid.",
      )
    }
    if (visited.has(candidate)) {
      throw new ScopeError(
        "session_unknown",
        "The requesting conversation ancestry contains a cycle.",
      )
    }
    if (depth === MAX_ANCESTRY_DEPTH) {
      throw new ScopeError(
        "session_unknown",
        "The requesting conversation ancestry exceeds the supported depth.",
      )
    }

    visited.add(candidate)
    parent = candidate
    canonicalRoot = candidate
    current = candidate
  }

  return {
    session_id: sessionID,
    canonical_root_session_id: canonicalRoot,
    ...(parent === undefined ? {} : { parent_session_id: parent }),
  }
}

function errorResult(
  code: string,
  message: string,
  details: BridgeErrorDetails = {},
): ToolResult {
  const envelope: Record<string, unknown> = {
    ok: false,
    code,
    message,
  }
  if (details.next !== undefined) envelope.next = details.next
  if (details.fresh_observation_required !== undefined) {
    envelope.fresh_observation_required = details.fresh_observation_required
  }
  if (details.actions_replayed !== undefined) {
    envelope.actions_replayed = details.actions_replayed
  }
  if (details.may_have_acted !== undefined) {
    envelope.may_have_acted = details.may_have_acted
  }

  return {
    content: [
      {
        type: "text",
        text: JSON.stringify(envelope),
      },
    ],
    metadata: { isError: true },
  }
}

function executorFor(
  name: ToolName,
  bridge: BridgeClient,
  session: SessionReader,
): (input: unknown, call: ToolCall) => Promise<ToolResult> {
  return async (input, call): Promise<ToolResult> => {
    try {
      throwIfAborted(call.signal)
      const arguments_ = validateToolArguments(name, input)
      const trustedScope = await resolveTrustedScope(session, call.sessionID)
      throwIfAborted(call.signal)

      return await bridge.call(
        {
          operation: name,
          arguments: arguments_,
          trusted_scope: trustedScope,
        },
        call.signal,
      )
    } catch (error) {
      if (call.signal?.aborted) throw abortReason(call.signal)
      if (error instanceof ValidationError) {
        return errorResult(error.code, error.message)
      }
      if (error instanceof ScopeError) {
        return errorResult(error.code, error.message)
      }
      if (error instanceof BridgeError) {
        return errorResult(error.code, error.message, error.details)
      }
      return errorResult(
        "computer_failed",
        "The XELOXY computer operation failed.",
      )
    }
  }
}

export function createPlugin(bridge: BridgeClient = createBridgeClient()): Plugin {
  return {
    id: PLUGIN_ID,
    async setup(context: PluginContext): Promise<() => Promise<void>> {
      const registration = await context.tool.transform((editor) => {
        for (const definition of TOOL_DEFINITIONS) {
          editor.add({
            name: definition.name,
            description: definition.description,
            input: definition.input,
            options: { codemode: false },
            execute: executorFor(definition.name, bridge, context.session),
          })
        }
      })

      return async () => {
        await registration.dispose()
      }
    },
  }
}

const plugin = createPlugin()

export default plugin
