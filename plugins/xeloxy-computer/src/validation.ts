import {
  FORBIDDEN_MODEL_KEYS,
  TOOL_NAMES,
  type ToolName,
} from "./tools.ts"

export class ValidationError extends Error {
  readonly code = "invalid_arguments" as const

  constructor(message: string) {
    super(message)
    this.name = "ValidationError"
  }
}

const normalizeKey = (key: string): string => key.replace(/[^a-z0-9]/gi, "").toLowerCase()

const FORBIDDEN_NORMALIZED_KEYS = new Set(FORBIDDEN_MODEL_KEYS.map(normalizeKey))

const isRecord = (value: unknown): value is Record<string, unknown> => {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return false
  const prototype = Object.getPrototypeOf(value)
  return prototype === Object.prototype || prototype === null
}

const hasOwn = (value: Record<string, unknown>, key: string): boolean =>
  Object.prototype.hasOwnProperty.call(value, key)

/**
 * Rejects authority and credential fields anywhere in model input. This is a
 * second line of defence: every public schema is also closed to unknown keys.
 */
export function assertNoForbiddenModelKeys(value: unknown): void {
  const ancestors = new Set<object>()

  const walk = (current: unknown, depth: number): void => {
    if (depth > 32) {
      throw new ValidationError("Model arguments are nested too deeply.")
    }
    if (Array.isArray(current)) {
      for (const item of current) walk(item, depth + 1)
      return
    }
    if (!isRecord(current)) return
    if (ancestors.has(current)) {
      throw new ValidationError("Model arguments must not contain cyclic objects.")
    }

    ancestors.add(current)
    for (const [key, item] of Object.entries(current)) {
      if (FORBIDDEN_NORMALIZED_KEYS.has(normalizeKey(key))) {
        throw new ValidationError(`Argument key "${key}" is not allowed.`)
      }
      walk(item, depth + 1)
    }
    ancestors.delete(current)
  }

  walk(value, 0)
}

function assertObject(value: unknown): asserts value is Record<string, unknown> {
  if (!isRecord(value)) {
    throw new ValidationError("Arguments must be a JSON object.")
  }
}

function assertAllowedKeys(value: Record<string, unknown>, allowed: readonly string[]): void {
  const allowedKeys = new Set(allowed)
  for (const key of Object.keys(value)) {
    if (!allowedKeys.has(key)) {
      throw new ValidationError(`Unexpected argument "${key}".`)
    }
  }
}

function requiredString(
  value: Record<string, unknown>,
  key: string,
  minimum: number,
  maximum: number,
): string {
  const candidate = value[key]
  if (typeof candidate !== "string") {
    throw new ValidationError(`Argument "${key}" must be a string.`)
  }
  if (candidate.length < minimum || candidate.length > maximum) {
    throw new ValidationError(
      `Argument "${key}" must contain between ${minimum} and ${maximum} characters.`,
    )
  }
  return candidate
}

function optionalBoolean(value: Record<string, unknown>, key: string): boolean | undefined {
  if (!hasOwn(value, key)) return undefined
  const candidate = value[key]
  if (typeof candidate !== "boolean") {
    throw new ValidationError(`Argument "${key}" must be a boolean.`)
  }
  return candidate
}

function optionalString(
  value: Record<string, unknown>,
  key: string,
  minimum: number,
  maximum: number,
): string | undefined {
  if (!hasOwn(value, key)) return undefined
  return requiredString(value, key, minimum, maximum)
}

function optionalEnum<T extends string>(
  value: Record<string, unknown>,
  key: string,
  allowed: readonly T[],
): T | undefined {
  if (!hasOwn(value, key)) return undefined
  const candidate = value[key]
  if (typeof candidate !== "string" || !allowed.includes(candidate as T)) {
    throw new ValidationError(`Argument "${key}" must be one of: ${allowed.join(", ")}.`)
  }
  return candidate as T
}

function requiredInteger(
  value: Record<string, unknown>,
  key: string,
  minimum: number,
  maximum: number,
): number {
  const candidate = value[key]
  if (typeof candidate !== "number" || !Number.isInteger(candidate)) {
    throw new ValidationError(`Argument "${key}" must be an integer.`)
  }
  if (candidate < minimum || candidate > maximum) {
    throw new ValidationError(
      `Argument "${key}" must be between ${minimum} and ${maximum}.`,
    )
  }
  return candidate
}

function optionalInteger(
  value: Record<string, unknown>,
  key: string,
  minimum: number,
  maximum: number,
): number | undefined {
  if (!hasOwn(value, key)) return undefined
  return requiredInteger(value, key, minimum, maximum)
}

function coordinate(
  value: Record<string, unknown>,
  key: "x" | "y",
): number {
  return requiredInteger(value, key, 0, 100_000)
}

function point(value: unknown): { x: number; y: number } {
  if (!isRecord(value)) {
    throw new ValidationError("Drag path entries must be objects.")
  }
  assertAllowedKeys(value, ["x", "y"])
  return {
    x: coordinate(value, "x"),
    y: coordinate(value, "y"),
  }
}

function action(value: unknown): Record<string, unknown> {
  if (!isRecord(value)) {
    throw new ValidationError("Each action must be an object.")
  }

  const type = value.type
  if (typeof type !== "string") {
    throw new ValidationError("Each action must have a string type.")
  }

  switch (type) {
    case "move":
    case "click":
    case "double_click":
    case "triple_click":
    case "right_click": {
      assertAllowedKeys(value, ["type", "x", "y"])
      return {
        type,
        x: coordinate(value, "x"),
        y: coordinate(value, "y"),
      }
    }
    case "scroll": {
      assertAllowedKeys(value, ["type", "x", "y", "delta_x", "delta_y"])
      return {
        type,
        x: coordinate(value, "x"),
        y: coordinate(value, "y"),
        delta_x: requiredInteger(value, "delta_x", -1_200, 1_200),
        delta_y: requiredInteger(value, "delta_y", -1_200, 1_200),
      }
    }
    case "drag": {
      assertAllowedKeys(value, ["type", "path", "smooth"])
      const rawPath = value.path
      if (!Array.isArray(rawPath) || rawPath.length < 2 || rawPath.length > 256) {
        throw new ValidationError("A drag path must contain between 2 and 256 points.")
      }
      const smooth = optionalBoolean(value, "smooth")
      return {
        type,
        path: rawPath.map(point),
        ...(smooth === undefined ? {} : { smooth }),
      }
    }
    case "type": {
      assertAllowedKeys(value, ["type", "text"])
      return {
        type,
        text: requiredString(value, "text", 1, 8_000),
      }
    }
    case "key": {
      assertAllowedKeys(value, ["type", "key"])
      return {
        type,
        key: requiredString(value, "key", 1, 16),
      }
    }
    case "wait": {
      assertAllowedKeys(value, ["type", "ms"])
      return {
        type,
        ms: requiredInteger(value, "ms", 50, 3_000),
      }
    }
    default:
      throw new ValidationError(`Unsupported action type "${type}".`)
  }
}

function emptyArguments(value: Record<string, unknown>): Record<string, unknown> {
  assertAllowedKeys(value, [])
  return {}
}

function validateOpen(value: Record<string, unknown>): Record<string, unknown> {
  assertAllowedKeys(value, ["app_id", "purpose", "screenshot"])
  const screenshot = optionalBoolean(value, "screenshot")
  return {
    app_id: requiredString(value, "app_id", 1, 256),
    purpose: requiredString(value, "purpose", 1, 500),
    ...(screenshot === undefined ? {} : { screenshot }),
  }
}

function validateObserve(value: Record<string, unknown>): Record<string, unknown> {
  assertAllowedKeys(value, ["include_image", "elements", "menus"])
  const includeImage = optionalBoolean(value, "include_image")
  const elements = optionalEnum(value, "elements", ["interactive", "all", "none"])
  const menus = optionalBoolean(value, "menus")
  return {
    ...(includeImage === undefined ? {} : { include_image: includeImage }),
    ...(elements === undefined ? {} : { elements }),
    ...(menus === undefined ? {} : { menus }),
  }
}

function validateAct(value: Record<string, unknown>): Record<string, unknown> {
  assertAllowedKeys(value, [
    "observation_id",
    "action",
    "actions",
    "intent",
    "screenshot",
    "pacing",
    "retry_ms",
  ])

  const observationId = requiredString(value, "observation_id", 1, 256)
  if (!/^[A-Za-z0-9_-]+$/.test(observationId)) {
    throw new ValidationError('Argument "observation_id" contains unsupported characters.')
  }

  const hasAction = hasOwn(value, "action")
  const hasActions = hasOwn(value, "actions")
  if (hasAction === hasActions) {
    throw new ValidationError('Provide exactly one of "action" or "actions".')
  }

  let actions: Record<string, unknown>[]
  if (hasAction) {
    actions = [action(value.action)]
  } else {
    const rawActions = value.actions
    if (!Array.isArray(rawActions) || rawActions.length < 1 || rawActions.length > 8) {
      throw new ValidationError('Argument "actions" must contain between 1 and 8 actions.')
    }
    actions = rawActions.map(action)
  }

  const intent = optionalString(value, "intent", 1, 120)
  const screenshot = optionalBoolean(value, "screenshot")
  const pacing = optionalEnum(value, "pacing", ["fast", "wait", "wait_retry"])
  const retryMs = optionalInteger(value, "retry_ms", 100, 5_000)

  if (retryMs !== undefined && pacing !== "wait_retry") {
    throw new ValidationError('Argument "retry_ms" requires pacing "wait_retry".')
  }

  return {
    observation_id: observationId,
    actions,
    ...(intent === undefined ? {} : { intent }),
    ...(screenshot === undefined ? {} : { screenshot }),
    ...(pacing === undefined ? {} : { pacing }),
    ...(retryMs === undefined ? {} : { retry_ms: retryMs }),
  }
}

function validateZoom(value: Record<string, unknown>): Record<string, unknown> {
  assertAllowedKeys(value, ["observation_id", "x", "y", "width", "height"])
  const observationId = requiredString(value, "observation_id", 1, 256)
  if (!/^[A-Za-z0-9_-]+$/.test(observationId)) {
    throw new ValidationError('Argument "observation_id" contains unsupported characters.')
  }
  return {
    observation_id: observationId,
    x: coordinate(value, "x"),
    y: coordinate(value, "y"),
    width: requiredInteger(value, "width", 8, 100_000),
    height: requiredInteger(value, "height", 8, 100_000),
  }
}

/** Validate and normalize one model-facing tool call. */
export function validateToolArguments(name: ToolName, raw: unknown): Record<string, unknown> {
  if (!TOOL_NAMES.includes(name)) {
    throw new ValidationError(`Unknown computer tool "${name}".`)
  }

  assertNoForbiddenModelKeys(raw)
  assertObject(raw)

  switch (name) {
    case "computer_discover":
      return emptyArguments(raw)
    case "computer_open":
      return validateOpen(raw)
    case "computer_observe":
      return validateObserve(raw)
    case "computer_act":
      return validateAct(raw)
    case "computer_zoom":
      return validateZoom(raw)
    case "computer_status":
      return emptyArguments(raw)
    case "computer_close":
      return emptyArguments(raw)
  }
}
