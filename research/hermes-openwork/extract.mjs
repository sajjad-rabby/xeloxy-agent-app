// Extract the decision-ready facts from a REA JavaScript application evidence
// bundle. Run with:
//   node extract.mjs <evidence.json> <out.md>
import { readFileSync, writeFileSync } from "node:fs";

const [, , input, output] = process.argv;
const bytes = readFileSync(input);
const utf16 = bytes.length >= 2 && bytes[0] === 0xff && bytes[1] === 0xfe;
const raw = utf16 ? bytes.toString("utf16le").replace(/^\uFEFF/, "") : bytes.toString("utf8");
const doc = JSON.parse(raw);
const result = doc.normalized_result ?? {};
const nodes = result.graph?.nodes ?? [];
const props = (n) => n.observations?.[0]?.properties ?? {};
const source = (n) =>
  n.observations?.[0]?.evidence?.location?.value?.source ??
  n.observations?.[0]?.evidence?.location?.value?.path ??
  "";

const kinds = new Map();
for (const n of nodes) kinds.set(n.kind, (kinds.get(n.kind) ?? 0) + 1);

// The IPC surface: the channel names the renderer and the main process use.
const channels = new Map();
for (const n of nodes) {
  if (n.kind !== "ipc-channel" && n.kind !== "ipc-handler") continue;
  const p = props(n);
  const channel = p.channel;
  if (!channel) continue;
  const entry = channels.get(channel) ?? { channel, sides: new Set(), modes: new Set(), sources: new Set() };
  if (p.side) entry.sides.add(p.side);
  if (p.mode) entry.modes.add(p.mode);
  if (p.operation) entry.modes.add(p.operation);
  const src = source(n);
  if (src) entry.sources.add(src);
  channels.set(channel, entry);
}

// The context bridge API: the desktop surface the renderer is given.
const bridges = nodes
  .filter((n) => n.kind === "context-bridge-api")
  .map((n) => ({
    world: props(n).world ?? "",
    api: props(n).api_key ?? "",
    members: props(n).members ?? [],
  }));

// Storage keys that are real names rather than call expressions.
const storage = nodes
  .filter((n) => n.kind === "storage")
  .map((n) => ({
    ns: n.identity?.namespace ?? "",
    key: n.identity?.key ?? "",
    mechanism: props(n).mechanism ?? "",
  }))
  .filter((s) => !s.key.startsWith("call:") && !s.key.startsWith("window."))
  .sort((a, b) => a.ns.localeCompare(b.ns) || a.key.localeCompare(b.key));

// Endpoints that look like a real URL or path rather than a property read.
const endpoints = nodes
  .filter((n) => n.kind === "endpoint")
  .map((n) => ({
    ns: n.identity?.namespace ?? "",
    key: n.identity?.key ?? "",
    mechanism: props(n).mechanism ?? "",
    source: source(n),
  }))
  .filter((e) => /^(https?:|\/|\.\/)|\/[a-z]/.test(e.key))
  .sort((a, b) => a.key.localeCompare(b.key));

const packages = nodes
  .filter((n) => n.kind === "package")
  .map((n) => ({
    path: props(n).path ?? "",
    name: props(n).name ?? "",
    version: props(n).version ?? "",
  }))
  .sort((a, b) => a.name.localeCompare(b.name));

const addons = nodes
  .filter((n) => n.kind === "native-addon")
  .map((n) => ({ path: props(n).path ?? "", bytes: props(n).bytes ?? 0 }))
  .sort((a, b) => b.bytes - a.bytes);

const windows = nodes
  .filter((n) => n.kind === "browser-window")
  .map((n) => ({
    source: props(n).source_path ?? "",
    options: props(n).options_status ?? "",
    preload: props(n).preload_path ?? "",
  }));

const renderers = nodes
  .filter((n) => n.kind === "electron-renderer")
  .map((n) => ({
    declared: props(n).declared_path ?? "",
    resolved: props(n).resolved_path ?? "",
    status: props(n).resolution_status ?? "",
  }));

const lines = [];
lines.push(`# ${doc.subject?.name ?? "application"}: REA evidence extract`);
lines.push("");
lines.push(`- evidence id: \`${doc.evidence_id}\``);
lines.push(`- provider: ${doc.provider?.name} ${doc.provider?.version}`);
lines.push(`- format: ${doc.subject?.format}`);
lines.push(`- root sha256: \`${doc.subject?.digest?.sha256}\``);
lines.push(`- local path: \`${doc.subject?.local_path}\``);
lines.push(`- graph nodes: ${nodes.length}`);
lines.push(`- inventory manifest: \`${result.inventory_manifest_id}\``);
lines.push(`- integrity contradictions: ${(result.integrity_contradictions ?? []).length}`);
lines.push("");
lines.push("## Node kinds");
lines.push("");
lines.push("| kind | count |");
lines.push("|---|---|");
for (const [kind, count] of [...kinds.entries()].sort((a, b) => b[1] - a[1])) {
  lines.push(`| ${kind} | ${count} |`);
}
lines.push("");

if (renderers.length) {
  lines.push("## Electron entrypoint");
  lines.push("");
  for (const r of renderers) {
    lines.push(`- declared \`${r.declared}\`, resolved \`${r.resolved}\`, status ${r.status}`);
  }
  lines.push("");
}

if (channels.size) {
  lines.push(`## IPC channels (${channels.size})`);
  lines.push("");
  lines.push("| channel | sides | modes | source |");
  lines.push("|---|---|---|---|");
  for (const entry of [...channels.values()].sort((a, b) => a.channel.localeCompare(b.channel))) {
    lines.push(
      `| \`${entry.channel}\` | ${[...entry.sides].join(", ")} | ${[...entry.modes].join(", ")} | \`${[...entry.sources][0] ?? ""}\` |`,
    );
  }
  lines.push("");
}

if (bridges.length) {
  for (const bridge of bridges) {
    lines.push(`## Context bridge API: \`${bridge.api}\` (${bridge.world})`);
    lines.push("");
    lines.push(`${bridge.members.length} members:`);
    lines.push("");
    for (const member of bridge.members) lines.push(`- \`${member}\``);
    lines.push("");
  }
}

if (storage.length) {
  lines.push(`## Storage keys (${storage.length})`);
  lines.push("");
  lines.push("| namespace | key | mechanism |");
  lines.push("|---|---|---|");
  for (const s of storage) lines.push(`| ${s.ns} | \`${s.key}\` | ${s.mechanism} |`);
  lines.push("");
}

if (endpoints.length) {
  lines.push(`## URL and path endpoints (${endpoints.length})`);
  lines.push("");
  lines.push("| key | mechanism | source |");
  lines.push("|---|---|---|");
  for (const e of endpoints) lines.push(`| \`${e.key}\` | ${e.mechanism} | \`${e.source}\` |`);
  lines.push("");
}

if (packages.length) {
  lines.push(`## Packages (${packages.length})`);
  lines.push("");
  lines.push("| name | version | path |");
  lines.push("|---|---|---|");
  for (const p of packages) lines.push(`| ${p.name} | ${p.version} | \`${p.path}\` |`);
  lines.push("");
}

if (addons.length) {
  lines.push(`## Native addons (${addons.length})`);
  lines.push("");
  for (const a of addons) {
    lines.push(`- \`${a.path}\` (${a.bytes.toLocaleString("en-US")} bytes)`);
  }
  lines.push("");
}

if (windows.length) {
  lines.push(`## Browser windows (${windows.length})`);
  lines.push("");
  for (const w of windows) {
    lines.push(`- \`${w.source}\`, options ${w.options}, preload ${w.preload || "none"}`);
  }
  lines.push("");
}

writeFileSync(output, lines.join("\n"), "utf8");
console.log(
  `${input} -> ${output}: ${channels.size} channels, ${storage.length} storage, ${endpoints.length} endpoints, ${packages.length} packages`,
);
