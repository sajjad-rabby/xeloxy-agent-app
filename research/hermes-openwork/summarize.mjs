// Summarize a REA JavaScript application evidence bundle without loading the
// whole file into the agent context. Run with:
//   node summarize.mjs <evidence.json> <out.md>
import { readFileSync, writeFileSync } from "node:fs";

const [, , input, output] = process.argv;
const bytes = readFileSync(input);
// PowerShell's redirection writes UTF-16LE, so the encoding is detected
// from the byte order mark rather than assumed.
const utf16 = bytes.length >= 2 && bytes[0] === 0xff && bytes[1] === 0xfe;
const raw = utf16 ? bytes.toString("utf16le").replace(/^\uFEFF/, "") : bytes.toString("utf8");
const doc = JSON.parse(raw);
const result = doc.normalized_result ?? {};
const graph = result.graph ?? {};
const nodes = graph.nodes ?? [];

const kinds = new Map();
for (const node of nodes) {
  kinds.set(node.kind, (kinds.get(node.kind) ?? 0) + 1);
}

const props = (node) => node.observations?.[0]?.properties ?? {};
const source = (node) =>
  node.observations?.[0]?.evidence?.location?.value?.source ??
  node.observations?.[0]?.evidence?.location?.value?.path ??
  "";

const artifacts = nodes
  .filter((n) => n.kind === "artifact")
  .map((n) => ({
    path: props(n).path ?? "",
    bytes: props(n).bytes ?? 0,
    kind: props(n).file_kind ?? "",
    markers: props(n).vendor_markers ?? [],
  }))
  .sort((a, b) => b.bytes - a.bytes);

const entries = nodes
  .filter((n) => n.kind === "asar-entry" || n.kind === "file-entry")
  .map((n) => ({
    path: n.identity?.path ?? "",
    bytes: props(n).bytes ?? 0,
  }))
  .sort((a, b) => b.bytes - a.bytes);

const endpoints = nodes
  .filter((n) => n.kind === "endpoint")
  .map((n) => ({
    ns: n.identity?.namespace ?? "",
    key: n.identity?.key ?? "",
    mechanism: props(n).mechanism ?? "",
    source: source(n),
  }))
  .sort((a, b) => a.ns.localeCompare(b.ns) || a.key.localeCompare(b.key));

const storage = nodes
  .filter((n) => n.kind === "storage")
  .map((n) => ({
    ns: n.identity?.namespace ?? "",
    key: n.identity?.key ?? "",
    mechanism: props(n).mechanism ?? "",
  }))
  .sort((a, b) => a.ns.localeCompare(b.ns) || a.key.localeCompare(b.key));

const renderers = nodes
  .filter((n) => n.kind === "electron-renderer")
  .map((n) => ({
    key: n.identity?.key ?? "",
    declared: props(n).declared_path ?? "",
    resolved: props(n).resolved_path ?? "",
    status: props(n).resolution_status ?? "",
  }));

const modules = nodes.filter((n) => n.kind === "javascript-module");
const totalBytes = [...artifacts, ...entries].reduce((sum, e) => sum + (e.bytes || 0), 0);
const fileCount = artifacts.length + entries.length;

const lines = [];
lines.push(`# ${doc.subject?.name ?? "application"}`);
lines.push("");
lines.push(`- evidence id: \`${doc.evidence_id}\``);
lines.push(`- provider: ${doc.provider?.name} ${doc.provider?.version}`);
lines.push(`- format: ${doc.subject?.format}`);
lines.push(`- root sha256: \`${doc.subject?.digest?.sha256}\``);
lines.push(`- local path: \`${doc.subject?.local_path}\``);
lines.push(`- graph schema: ${graph.schema}`);
lines.push(`- graph nodes: ${nodes.length}`);
lines.push(`- inventory manifest: \`${result.inventory_manifest_id}\``);
lines.push(`- inventory graph sha256: \`${result.inventory_graph_sha256}\``);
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
lines.push("## Inventory");
lines.push("");
lines.push(`- files inventoried: ${fileCount}`);
lines.push(`- total bytes: ${totalBytes.toLocaleString("en-US")}`);
lines.push(`- javascript modules: ${modules.length}`);
lines.push(`- endpoint nodes: ${endpoints.length}`);
lines.push(`- storage nodes: ${storage.length}`);
lines.push("");

if (renderers.length) {
  lines.push("## Electron entrypoints");
  lines.push("");
  lines.push("| key | declared | resolved | status |");
  lines.push("|---|---|---|---|");
  for (const r of renderers) {
    lines.push(`| \`${r.key}\` | \`${r.declared}\` | \`${r.resolved}\` | ${r.status} |`);
  }
  lines.push("");
}

if (endpoints.length) {
  lines.push("## Endpoints");
  lines.push("");
  lines.push("| namespace | key | mechanism | source |");
  lines.push("|---|---|---|---|");
  for (const e of endpoints) {
    lines.push(`| ${e.ns} | \`${e.key}\` | ${e.mechanism} | \`${e.source}\` |`);
  }
  lines.push("");
}

if (storage.length) {
  lines.push("## Storage");
  lines.push("");
  lines.push("| namespace | key | mechanism |");
  lines.push("|---|---|---|");
  for (const s of storage) {
    lines.push(`| ${s.ns} | \`${s.key}\` | ${s.mechanism} |`);
  }
  lines.push("");
}

const inventory = artifacts.length ? artifacts : entries;
if (inventory.length) {
  lines.push("## Largest files");
  lines.push("");
  lines.push("| path | bytes | kind |");
  lines.push("|---|---|---|");
  for (const entry of inventory.slice(0, 30)) {
    lines.push(`| \`${entry.path}\` | ${entry.bytes.toLocaleString("en-US")} | ${entry.kind ?? ""} |`);
  }
  lines.push("");
}

const markerFiles = artifacts.filter((a) => a.markers.length);
if (markerFiles.length) {
  lines.push("## Vendor markers");
  lines.push("");
  for (const file of markerFiles) {
    lines.push(`- \`${file.path}\`: ${file.markers.join(", ")}`);
  }
  lines.push("");
}

writeFileSync(output, lines.join("\n"), "utf8");
console.log(
  `${input} -> ${output}: ${nodes.length} nodes, ${fileCount} files, ${endpoints.length} endpoints, ${storage.length} storage`,
);
