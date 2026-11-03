#!/usr/bin/env python3
"""Extract resolved request/response schemas for selected OpenCode API operations.

Usage:
    python tools/extract_openapi.py <spec.json> [path ...]

Reads an OpenAPI 3.1 document captured from a running `opencode serve` instance
and prints the resolved JSON Schema for each requested path+method. Refs are
resolved locally so the output can be used to hand-write a Rust client without
guessing field names.
"""
from __future__ import annotations

import json
import sys
from typing import Any


def resolve(spec: dict[str, Any], node: Any, depth: int = 0) -> Any:
    """Recursively inline $ref pointers and collapse single-property allOf."""
    if depth > 40:
        return node
    if isinstance(node, dict):
        if "$ref" in node:
            ref = node["$ref"]
            if not isinstance(ref, str) or not ref.startswith("#/"):
                return node
            target: Any = spec
            for part in ref[2:].split("/"):
                part = part.replace("~1", "/").replace("~0", "~")
                if not isinstance(target, dict) or part not in target:
                    return {"$ref_unresolved": ref}
                target = target[part]
            merged = resolve(spec, target, depth + 1)
            extra = {k: v for k, v in node.items() if k != "$ref"}
            if extra and isinstance(merged, dict):
                merged = {**merged, **resolve(spec, extra, depth + 1)}
            return merged
        if "allOf" in node and isinstance(node["allOf"], list):
            merged_props: dict[str, Any] = {}
            required: list[str] = []
            rest: dict[str, Any] = {}
            for part in node["allOf"]:
                resolved = resolve(spec, part, depth + 1)
                if isinstance(resolved, dict):
                    merged_props.update(resolved.get("properties", {}) or {})
                    required.extend(resolved.get("required", []) or [])
                    for k, v in resolved.items():
                        if k not in ("properties", "required"):
                            rest[k] = v
            out = dict(rest)
            if merged_props:
                out["properties"] = merged_props
            if required:
                out["required"] = sorted(set(required))
            for k, v in node.items():
                if k != "allOf":
                    out.setdefault(k, resolve(spec, v, depth + 1))
            return out
        return {k: resolve(spec, v, depth + 1) for k, v in node.items()}
    if isinstance(node, list):
        return [resolve(spec, v, depth + 1) for v in node]
    return node


def summarize(schema: Any, indent: int = 0) -> str:
    """Render a compact, human-readable schema summary."""
    pad = "  " * indent
    if not isinstance(schema, dict):
        return f"{pad}{schema!r}"
    if schema.get("type") == "array":
        return f"{pad}array<{summarize(schema.get('items'), indent + 1)}>"
    if "enum" in schema:
        return f"{pad}enum{schema['enum']!r}"
    if "anyOf" in schema:
        return f"{pad}anyOf[\n" + "\n".join(
            summarize(v, indent + 1) for v in schema["anyOf"]) + f"\n{pad}]"
    if "oneOf" in schema:
        return f"{pad}oneOf[\n" + "\n".join(
            summarize(v, indent + 1) for v in schema["oneOf"]) + f"\n{pad}]"
    props = schema.get("properties")
    if props:
        req = set(schema.get("required", []) or [])
        lines = [f"{pad}object:"]
        for name, sub in props.items():
            mark = "*" if name in req else " "
            lines.append(f"{pad}  {mark}{name}: {summarize(sub, indent + 2).strip()}")
        return "\n".join(lines)
    if schema.get("type"):
        extra = ""
        if schema.get("format"):
            extra += f" <{schema['format']}>"
        if schema.get("default") is not None:
            extra += f" = {schema['default']!r}"
        return f"{pad}{schema['type']}{extra}"
    return f"{pad}{json.dumps(schema)[:200]}"


def main() -> int:
    if len(sys.argv) < 2:
        print(__doc__)
        return 2
    spec_path = sys.argv[1]
    wanted = sys.argv[2:] or [
        "/api/health",
        "/api/session",
        "/api/session/{sessionID}/prompt",
        "/api/session/{sessionID}/event",
        "/api/session/{sessionID}/interrupt",
        "/api/fs/list",
        "/api/fs/read/{path}",
        "/api/permission/request",
        "/api/session/{sessionID}/permission/{requestID}/reply",
        "/api/question/request",
        "/api/session/{sessionID}/question/{requestID}/reply",
        "/api/pty",
        "/api/pty/{ptyID}/connect",
        "/api/model",
        "/api/provider",
    ]
    with open(spec_path, "r", encoding="utf-8") as fh:
        spec = json.load(fh)

    paths = spec.get("paths", {})
    for target in wanted:
        path = target
        method = "get"
        if ":" in target:
            path, method = target.rsplit(":", 1)
        node = paths.get(path)
        if node is None:
            print(f"### {target}\n  (path not found)\n")
            continue
        op = node.get(method)
        if op is None:
            print(f"### {target}\n  (method not found; have: "
                  f"{[k for k in node if k in ('get','post','put','delete','patch')]})\n")
            continue
        print(f"### {method.upper()} {path}")
        print(f"  operationId: {op.get('operationId')}")
        if op.get("summary"):
            print(f"  summary: {op['summary']}")
        params = op.get("parameters") or []
        if params:
            print("  parameters:")
            for prm in params:
                sch = resolve(spec, prm.get("schema", {}))
                t = sch.get("type", "?") if isinstance(sch, dict) else "?"
                print(f"    - {prm.get('name')} in={prm.get('in')} type={t} "
                      f"required={prm.get('required', False)}")
        rb = op.get("requestBody")
        if rb:
            content = rb.get("content", {})
            for ctype, cobj in content.items():
                sch = resolve(spec, cobj.get("schema", {}))
                print(f"  requestBody ({ctype}):")
                print(summarize(sch, 2))
        for code, robj in (op.get("responses") or {}).items():
            content = robj.get("content", {})
            if not content:
                print(f"  response {code}: (no content)")
                continue
            for ctype, cobj in content.items():
                sch = resolve(spec, cobj.get("schema", {}))
                print(f"  response {code} ({ctype}):")
                print(summarize(sch, 2))
        print()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
