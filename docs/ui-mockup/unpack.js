// Unpack the approved mockup bundle into docs/ui-mockup/ as visual reference.
// The bundle is a design-tool format (x-dc / support.js). Nothing here is
// imported into the app: the pages are written out as plain HTML so they can
// be read and rendered side by side with the real WebView2.
const fs = require('fs');
const path = require('path');
const zlib = require('zlib');

const SRC = process.argv[2];
const OUT = process.argv[3];

const html = fs.readFileSync(SRC, 'utf8');

function scriptText(type) {
  const re = new RegExp(`<script type="${type}">([\\s\\S]*?)</script>`);
  const m = html.match(re);
  if (!m) throw new Error('missing script type ' + type);
  return m[1];
}

const manifest = JSON.parse(scriptText('__bundler/manifest'));
const pageOrder = JSON.parse(scriptText('__bundler/page_order'));
const template = JSON.parse(scriptText('__bundler/template'));

console.log('manifest entries:', Object.keys(manifest).length);
console.log('pages:', pageOrder.length);

// The root template names each screen in a <section class="board"> with an
// <h2> and an <iframe src="about:blank#uuid">. Use those headings as the
// file names so the reference reads the same way as the spec.
const names = [];
const secRe = /<section class="board"><h2>([^<]+)<\/h2><iframe src="about:blank#([0-9a-f-]{36})"/g;
let m;
while ((m = secRe.exec(template)) !== null) {
  names.push({ title: m[1], uuid: m[2] });
}
console.log('named screens:', names.map((n) => n.title).join(' | '));

function decode(entry) {
  const bytes = Buffer.from(entry.data, 'base64');
  return entry.compressed ? zlib.gunzipSync(bytes) : bytes;
}

fs.mkdirSync(OUT, { recursive: true });

const written = [];
for (const uuid of pageOrder) {
  const entry = manifest[uuid];
  if (!entry) {
    console.log('  page not in manifest:', uuid);
    continue;
  }
  const buf = decode(entry);
  const named = names.find((n) => n.uuid === uuid);
  const title = named ? named.title : uuid.slice(0, 8);
  const slug = title.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '');
  const file = path.join(OUT, `${slug}.html`);
  fs.writeFileSync(file, buf);
  written.push({ title, file, bytes: buf.length });
  console.log(`  ${title} -> ${file} (${buf.length} bytes)`);
}

// Keep the non-page assets (the design tool's own scripts and styles) out of
// the reference folder: they are the part the spec says not to import.
const pageSet = new Set(pageOrder);
const assetIndex = [];
for (const [uuid, entry] of Object.entries(manifest)) {
  if (pageSet.has(uuid)) continue;
  assetIndex.push({ uuid, mime: entry.mime, bytes: decode(entry).length });
}
fs.writeFileSync(
  path.join(OUT, 'ASSETS.json'),
  JSON.stringify({ source: path.basename(SRC), pages: written, otherAssets: assetIndex }, null, 2)
);

console.log('done:', written.length, 'pages');
