#!/usr/bin/env python3
"""Refactor the router catalog's `m(...)` helper to take grouped structs.

The helper had ten positional arguments, which trips clippy's
`too_many_arguments` lint. This rewrites the 18 call sites so the numeric
limits and the boolean flags are passed as `Limits` / `Flags` structs.

Usage: python tools/refactor_catalog_models.py crates/xeloxy-router/src/catalog.rs
"""
from __future__ import annotations

import re
import sys

CALL = re.compile(
    r"(?P<indent>[ \t]*)m\(\n"
    r"(?P<args>(?:[ \t]*[^\n]*\n){10})"
    r"[ \t]*\),\n"
)


def transform(match: re.Match[str]) -> str:
    indent = match.group("indent")
    lines = [line.strip().rstrip(",") for line in match.group("args").splitlines()]
    if len(lines) != 10:
        return match.group(0)

    model_id, provider_id, model, display, context, cost, ttft, caps, voice, local = lines

    inner = indent + "    "
    inner2 = inner + "    "
    inner3 = inner2 + "    "

    replacement = (
        f"{indent}m(\n"
        f"{inner}{model_id},\n"
        f"{inner}{provider_id},\n"
        f"{inner}{model},\n"
        f"{inner}{display},\n"
        f"{inner}Limits {{\n"
        f"{inner2}context_window: {context},\n"
        f"{inner2}cost_tier: {cost},\n"
        f"{inner2}ttft_ms: {ttft},\n"
        f"{inner}}},\n"
        f"{inner}{caps},\n"
        f"{inner}Flags {{\n"
        f"{inner2}voice_capable: {voice},\n"
        f"{inner2}local: {local},\n"
        f"{inner}}},\n"
        f"{indent}),\n"
    )
    return replacement


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__)
        return 2
    path = sys.argv[1]
    with open(path, "r", encoding="utf-8") as fh:
        source = fh.read()

    updated, count = CALL.subn(transform, source)
    if count == 0:
        print("no call sites rewritten")
        return 1

    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write(updated)
    print(f"rewrote {count} call sites in {path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
