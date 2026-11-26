#!/usr/bin/env python3
"""Write the software bill of materials and the third-party notices.

The list is read from the resolved dependency graph, so it always describes
the build that the lock file pins. The script fails when the numbers do not
agree, because a bill of materials that does not match the build is worse
than no bill at all.

    python tools/security/make-sbom.py           write the files
    python tools/security/make-sbom.py --check   fail when they are out of date
"""

from __future__ import annotations

import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import uuid
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SBOM_PATH = ROOT / "docs" / "sbom.cdx.json"
NOTICES_PATH = ROOT / "docs" / "THIRD_PARTY_NOTICES.md"
ROOT_NOTICES_PATH = ROOT / "THIRD_PARTY_NOTICES.md"
LOCK_PATH = ROOT / "Cargo.lock"

TOOL_NAME = "cargo-metadata-sbom"
TOOL_VERSION = "1.1"
APPLICATION = "XELOXY"
NAMESPACE = uuid.UUID("6f1a1f2c-0f6a-5a4b-9a1e-2c3d4e5f6a7b")
WORKSPACE_TOML = ROOT / "Cargo.toml"


def application_version() -> str:
    """The version the workspace names.

    The bill of materials describes the build the lock file pins, so its
    version is read from the workspace rather than written down twice. A
    version written down twice is a version that can disagree with the
    build.
    """
    text = WORKSPACE_TOML.read_text(encoding="utf-8")
    match = re.search(
        r'(?m)^\[workspace\.package\]\s*(?:(?!^\[).)*?^version\s*=\s*"([^"]+)"',
        text,
        flags=re.DOTALL,
    )
    if not match:
        fail("the workspace package version was not found")
    return match.group(1)


def fail(message: str) -> "NoReturn":  # type: ignore[valid-type]
    """Stop with a message that says what went wrong."""
    sys.stderr.write(f"make-sbom: {message}\n")
    raise SystemExit(1)


def cargo_command() -> list[str]:
    """The cargo to use. The caller may point CARGO at a full path."""
    found = os.environ.get("CARGO") or shutil.which("cargo")
    if not found:
        fail("cargo was not found; put it on PATH or set CARGO to its full path")
    return [found]


def read_metadata() -> dict:
    """The resolved dependency graph, read from the lock file."""
    result = subprocess.run(
        cargo_command()
        + ["metadata", "--locked", "--format-version", "1"],
        cwd=ROOT,
        capture_output=True,
    )
    if result.returncode != 0:
        sys.stderr.write(result.stderr.decode("utf-8", "replace"))
        fail(f"cargo metadata failed with code {result.returncode}")
    # The output holds crate descriptions with characters outside the
    # Windows code page, so it is decoded as UTF-8 rather than as text.
    try:
        return json.loads(result.stdout.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as error:
        fail(f"the dependency graph could not be read: {error}")


def registry_packages(metadata: dict) -> list[dict]:
    """The crates from the registry, in a stable order."""
    packages = [package for package in metadata["packages"] if package.get("source")]
    packages.sort(key=lambda package: (package["name"], package["version"]))
    return packages


def direct_packages(metadata: dict) -> list[dict]:
    """The crates the workspace names itself, in a stable order."""
    members = set(metadata["workspace_members"])
    by_id = {package["id"]: package for package in metadata["packages"]}
    chosen: dict[str, dict] = {}
    for node in metadata["resolve"]["nodes"]:
        if node["id"] not in members:
            continue
        for dependency in node["deps"]:
            package = by_id.get(dependency["pkg"])
            if package is None or not package.get("source"):
                continue
            chosen[package["name"]] = package
    return [chosen[name] for name in sorted(chosen)]


def version_key(version: str) -> tuple:
    """A sort key that puts the newer version first."""
    parts = re.split(r"[.+-]", version)
    key = []
    for part in parts:
        key.append((0, int(part)) if part.isdigit() else (1, part))
    return tuple(key)


def purl(package: dict) -> str:
    return f"pkg:cargo/{package['name']}@{package['version']}"


def component(package: dict) -> dict:
    """One library entry for the bill of materials."""
    entry = {
        "type": "library",
        "bom-ref": purl(package),
        "name": package["name"],
        "version": package["version"],
        "purl": purl(package),
        "licenses": [{"license": {"id": package["license"]}}],
        "description": package.get("description") or "",
    }
    repository = package.get("repository")
    if repository:
        entry["externalReferences"] = [{"type": "vcs", "url": repository}]
    else:
        entry["externalReferences"] = [
            {
                "type": "distribution",
                "url": f"https://crates.io/crates/{package['name']}/{package['version']}",
            }
        ]
    return entry


def generation_time() -> str:
    """The time of the generation, in the form the documents use."""
    epoch = os.environ.get("SOURCE_DATE_EPOCH")
    if epoch and epoch.isdigit():
        moment = datetime.fromtimestamp(int(epoch), tz=timezone.utc)
    else:
        moment = datetime.now(timezone.utc)
    return moment.strftime("%Y-%m-%dT%H:%M:%S.") + f"{moment.microsecond // 1000:03d}Z"


def build_sbom(packages: list[dict], stamp: str, version: str) -> dict:
    """The bill of materials, in the CycloneDX 1.5 shape."""
    components = [component(package) for package in packages]
    digest = hashlib.sha256(
        json.dumps(components, sort_keys=True, separators=(",", ":")).encode("utf-8")
    ).hexdigest()
    lock_digest = hashlib.sha256(LOCK_PATH.read_bytes()).hexdigest()
    return {
        "bomFormat": "CycloneDX",
        "specVersion": "1.5",
        "serialNumber": f"urn:uuid:{uuid.uuid5(NAMESPACE, digest)}",
        "version": 1,
        "metadata": {
            "timestamp": stamp,
            "tools": [{"vendor": APPLICATION, "name": TOOL_NAME, "version": TOOL_VERSION}],
            "component": {
                "type": "application",
                "name": APPLICATION,
                "version": version,
                "purl": f"pkg:cargo/{APPLICATION.lower()}@{version}",
            },
            "properties": [
                {"name": "xeloxy:cargo-lock-sha256", "value": lock_digest},
                {"name": "xeloxy:package-count", "value": str(len(components))},
            ],
        },
        "components": components,
    }


def build_notices(packages: list[dict], stamp: str) -> str:
    """The notices, grouped by licence."""
    groups: dict[str, list[str]] = {}
    for package in packages:
        groups.setdefault(package["license"], []).append(
            f"{package['name']} {package['version']}"
        )
    lines = [
        "# XELOXY third-party notices",
        "",
        f"Generated {stamp} from `cargo metadata`. {len(packages)} packages in the resolved dependency graph.",
        "This list covers the Rust dependency graph. JavaScript dependencies are vendored or embedded and are reviewed separately in the licence audit.",
        "",
        "## Licence groups",
        "",
    ]
    ordered = sorted(groups.items(), key=lambda item: (-len(item[1]), item[0]))
    for licence, members in ordered:
        lines.append(f"### {licence} ({len(members)})")
        lines.append("")
        lines.append(", ".join(sorted(members)))
        lines.append("")
    return "\n".join(lines).rstrip("\n") + "\n"


def direct_table(packages: list[dict]) -> str:
    """The table of the crates the workspace names itself."""
    versions: dict[str, list[str]] = {}
    licences: dict[str, str] = {}
    for package in packages:
        versions.setdefault(package["name"], []).append(package["version"])
        licences[package["name"]] = package["license"]
    lines = ["| Crate | Version | Licence |", "|---|---|---|"]
    for name in sorted(versions):
        ordered = sorted(set(versions[name]), key=version_key, reverse=True)
        lines.append(f"| {name} | {', '.join(ordered)} | {licences[name]} |")
    return "\n".join(lines)


def git_revision() -> str:
    """The revision the files were written from."""
    try:
        result = subprocess.run(
            ["git", "rev-parse", "--short", "HEAD"],
            cwd=ROOT,
            capture_output=True,
        )
    except OSError:
        return "unknown"
    if result.returncode != 0:
        return "unknown"
    return result.stdout.decode("utf-8", "replace").strip() or "unknown"


def git_branch() -> str:
    """The branch the files were written from."""
    try:
        result = subprocess.run(
            ["git", "rev-parse", "--abbrev-ref", "HEAD"],
            cwd=ROOT,
            capture_output=True,
        )
    except OSError:
        return "unknown"
    if result.returncode != 0:
        return "unknown"
    return result.stdout.decode("utf-8", "replace").strip() or "unknown"


def patch_root_notices(text: str, table: str, stamp: str) -> str:
    """Put the fresh table and date into the hand-written notices."""
    text = re.sub(r"^Date: .*$", f"Date: {stamp[:10]}", text, count=1, flags=re.MULTILINE)
    text = re.sub(
        r"^Revision: `[^`]*` \(branch `[^`]*`\)$",
        f"Revision: `{git_revision()}` (branch `{git_branch()}`)",
        text,
        count=1,
        flags=re.MULTILINE,
    )
    pattern = re.compile(
        r"^\| Crate \| Version \| Licence \|\n\|---\|---\|---\|\n(?:\|.*\n)+",
        flags=re.MULTILINE,
    )
    if not pattern.search(text):
        fail("the direct dependency table was not found in the root notices")
    text = pattern.sub(table + "\n", text, count=1)
    text = re.sub(
        r"```powershell\ncargo metadata --format-version 1 \| ConvertFrom-Json \|\n"
        r"  ForEach-Object \{ \$_\.packages \} \|\n"
        r"  Where-Object \{ \$_\.source \} \|\n"
        r"  Select-Object name, version, license\n```",
        "```powershell\npython tools/security/make-sbom.py\n```",
        text,
        count=1,
    )
    return text


def without_stamp(text: str) -> str:
    """The notices without the line that carries the time of the generation."""
    return re.sub(r"^Generated .*$", "Generated <stamp>", text, count=1, flags=re.MULTILINE)


def without_revision(text: str) -> str:
    """The root notices without the date and the revision of the generation."""
    text = re.sub(r"^Date: .*$", "Date: <date>", text, count=1, flags=re.MULTILINE)
    return re.sub(
        r"^Revision: `[^`]*` \(branch `[^`]*`\)$",
        "Revision: <revision>",
        text,
        count=1,
        flags=re.MULTILINE,
    )


def write(path: Path, text: str) -> None:
    """Write a file with line feeds and no byte order mark."""
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8", newline="\n") as handle:
        handle.write(text)


def main() -> int:
    check_only = "--check" in sys.argv[1:]
    metadata = read_metadata()
    packages = registry_packages(metadata)
    direct = direct_packages(metadata)
    stamp = generation_time()

    sbom = build_sbom(packages, stamp, application_version())
    notices = build_notices(packages, stamp)
    root_text = patch_root_notices(
        ROOT_NOTICES_PATH.read_text(encoding="utf-8"), direct_table(direct), stamp
    )

    # The three files have to describe the same graph. A number that does not
    # match is a sign that something was left out, so the run stops.
    component_count = len(sbom["components"])
    if component_count != len(packages):
        fail(
            f"the bill of materials holds {component_count} components "
            f"but the graph holds {len(packages)} packages"
        )
    stated = re.search(r"(\d+) packages in the resolved dependency graph", notices)
    if not stated or int(stated.group(1)) != component_count:
        fail("the notices do not state the number of packages the graph holds")
    rows = len(direct_table(direct).splitlines()) - 2
    if rows != len(direct):
        fail("the direct dependency table does not hold every direct dependency")

    if check_only:
        stale = []
        if not SBOM_PATH.exists():
            stale.append(str(SBOM_PATH.relative_to(ROOT)))
        else:
            current = json.loads(SBOM_PATH.read_text(encoding="utf-8"))
            if current.get("components") != sbom["components"]:
                stale.append(str(SBOM_PATH.relative_to(ROOT)))
            elif current.get("metadata", {}).get("properties") != sbom["metadata"]["properties"]:
                stale.append(str(SBOM_PATH.relative_to(ROOT)))
        if not NOTICES_PATH.exists() or without_stamp(
            NOTICES_PATH.read_text(encoding="utf-8")
        ) != without_stamp(notices):
            stale.append(str(NOTICES_PATH.relative_to(ROOT)))
        if not ROOT_NOTICES_PATH.exists() or without_revision(
            ROOT_NOTICES_PATH.read_text(encoding="utf-8")
        ) != without_revision(root_text):
            stale.append(str(ROOT_NOTICES_PATH.relative_to(ROOT)))
        if stale:
            fail("these files do not match the lock file: " + ", ".join(stale))
        print(f"make-sbom: {component_count} packages, the files match the lock file")
        return 0

    write(SBOM_PATH, json.dumps(sbom, indent=2, ensure_ascii=False) + "\n")
    write(NOTICES_PATH, notices)
    write(ROOT_NOTICES_PATH, root_text)
    print(
        f"make-sbom: {component_count} packages, {len(direct)} direct dependencies, "
        f"written to {SBOM_PATH.relative_to(ROOT)}, {NOTICES_PATH.relative_to(ROOT)} "
        f"and {ROOT_NOTICES_PATH.relative_to(ROOT)}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
