# app.asar

- evidence id: `ev_f16f1af5dd5d498f5cc129cb560e7a4c0a5ff3c346e5fa3bf34404830b8f31f4`
- provider: REA JavaScript application analyzer 1
- format: asar
- root sha256: `ee2217011e79985a45d01eedfd8dc941803b172da1092dc2a9f420ad12a20120`
- local path: `C:\Users\Sajjad\AppData\Local\hermes\hermes-agent\apps\desktop\release\win-unpacked\resources\app.asar`
- graph schema: JavaScriptApplicationGraph
- graph nodes: 11456
- inventory manifest: `agm_24b4c42634d4190bd890d9beabbc33cd04b2f1e25cdbd1d551bcf31552932cba`
- inventory graph sha256: `6639928f6cfdc9ceac3a76dd11791485308e8067f9742b7a908cdbcd89128e4f`
- integrity contradictions: 0

## Node kinds

| kind | count |
|---|---|
| javascript-module | 7283 |
| asar-entry | 1020 |
| javascript-asset | 1006 |
| javascript-expression | 699 |
| javascript-chunk | 641 |
| ipc-channel | 329 |
| ipc-handler | 293 |
| endpoint | 92 |
| storage | 40 |
| source-map | 19 |
| artifact | 11 |
| browser-window | 11 |
| native-addon | 4 |
| package | 3 |
| worker | 2 |
| electron-main | 1 |
| electron-renderer | 1 |
| context-bridge-api | 1 |

## Inventory

- files inventoried: 1031
- total bytes: 48,008,325
- javascript modules: 7283
- endpoint nodes: 92
- storage nodes: 40

## Electron entrypoints

| key | declared | resolved | status |
|---|---|---|---|
| `electron-renderer:html-reference:dist/index.html` | `dist/index.html` | `dist/index.html` | resolved |

## Endpoints

| namespace | key | mechanism | source |
|---|---|---|---|
| network | `` | call:rangeMap.delete | `dist/electron-main.mjs` |
| network | `./emojibase/en/data.json` | call:fetch | `dist/assets/main-DiDP7Pay.js` |
| network | `./emojibase/en/shortcodes/emojibase.json` | call:fetch | `dist/assets/main-DiDP7Pay.js` |
| network | `\@eqnsw` | call:t.gullet.macros.get | `dist/assets/katex-DneLXh5C.js` |
| network | `\|` | call:t.macros.get | `dist/assets/katex-DneLXh5C.js` |
| network | `\current@color` | call:t.parser.gullet.macros.get | `dist/assets/katex-DneLXh5C.js` |
| network | `\df@tag` | call:t.gullet.macros.get | `dist/assets/katex-DneLXh5C.js` |
| network | `|` | call:t.macros.get | `dist/assets/katex-DneLXh5C.js` |
| network | `activity-toasts` | call:e.storage.get | `dist/assets/main-DiDP7Pay.js` |
| network | `agent` | call:e.get | `dist/assets/plugin-catalog-install-C1AdNq0R.js` |
| network | `archived` | call:searchParams.get | `dist/electron-main.mjs` |
| network | `boundary` | call:t.delete | `dist/assets/64PMEAB3-BB0ykxzd.js` |
| network | `clarify.respond` | call:request | `dist/assets/actions-BthSvD2h.js` |
| network | `class` | call:e.actor.properties.get | `dist/assets/PUAMC4MJ-B7mBduAs.js` |
| network | `cli.exec` | call:t.request | `dist/assets/profile-ops-D5E8MN4Q.js` |
| network | `client.capabilities` | call:request | `dist/assets/storage-C0O6CN6B.js` |
| network | `CN` | call:subject.get | `dist/electron-main.mjs` |
| network | `config` | call:n.get | `dist/assets/capabilities-BScBjxv6.js` |
| network | `config.set` | call:t.request | `dist/assets/main-DiDP7Pay.js` |
| network | `connection` | call:e.get | `dist/assets/capabilities-BScBjxv6.js` |
| network | `connection.respond` | call:request | `dist/assets/capabilities-BScBjxv6.js` |
| network | `connector` | call:i.delete | `dist/assets/capabilities-BScBjxv6.js` |
| network | `destinationHead` | call:fields.get | `dist/electron-main.mjs` |
| network | `diagnostics.share_nous` | call:n.request | `dist/assets/error-boundary-ODyIn1yg.js` |
| network | `edge` | call:t.delete | `dist/assets/64PMEAB3-BB0ykxzd.js` |
| network | `extension/package.json` | call:records.get | `dist/electron-main.mjs` |
| network | `field` | call:t.delete | `dist/assets/settings-CT4HNewd.js` |
| network | `field` | call:t.get | `dist/assets/subpages-BJ_HnitB.js` |
| network | `font-size` | call:n.get | `dist/assets/BGW36YJW-9TlwiXvl.js` |
| network | `font-style` | call:n.get | `dist/assets/BGW36YJW-9TlwiXvl.js` |
| network | `font-weight` | call:n.get | `dist/assets/BGW36YJW-9TlwiXvl.js` |
| network | `group-chat-tombstones` | call:e.storage.get | `dist/assets/main-DiDP7Pay.js` |
| network | `group-chats` | call:e.storage.get | `dist/assets/main-DiDP7Pay.js` |
| network | `head` | call:fields.get | `dist/electron-main.mjs` |
| network | `hermes:radio:artist-lookup` | call:navigator.locks.request | `dist/assets/main-DiDP7Pay.js` |
| network | `image.generate` | call:t.request | `dist/assets/profile-ops-D5E8MN4Q.js` |
| network | `image.generate` | call:Qn.request | `dist/assets/main-DiDP7Pay.js` |
| network | `index` | call:e.delete | `dist/assets/vendor-react-Blv46wfu.js` |
| network | `kind` | call:r.delete | `dist/assets/settings-CT4HNewd.js` |
| network | `label` | call:d.get | `dist/assets/settings-CT4HNewd.js` |
| network | `lastHead` | call:fields.get | `dist/electron-main.mjs` |
| network | `limit` | call:searchParams.get | `dist/electron-main.mjs` |
| network | `local.artistRequestAt` | call:n.storage.get | `dist/assets/main-DiDP7Pay.js` |
| network | `local.favorites` | call:e.storage.get | `dist/assets/main-DiDP7Pay.js` |
| network | `local.station` | call:e.storage.get | `dist/assets/main-DiDP7Pay.js` |
| network | `local.volume` | call:e.storage.get | `dist/assets/main-DiDP7Pay.js` |
| network | `main` | call:a.get | `dist/assets/main-DiDP7Pay.js` |
| network | `messaging_exclude` | call:searchParams.get | `dist/electron-main.mjs` |
| network | `name` | call:n.get | `dist/assets/capabilities-BScBjxv6.js` |
| network | `offset` | call:searchParams.get | `dist/electron-main.mjs` |
| network | `order` | call:searchParams.get | `dist/electron-main.mjs` |
| network | `origin` | call:d.get | `dist/assets/settings-CT4HNewd.js` |
| network | `packages` | call:fields.get | `dist/electron-main.mjs` |
| network | `page` | call:t.get | `dist/assets/subpages-BJ_HnitB.js` |
| network | `page` | call:t.get | `dist/assets/settings-CT4HNewd.js` |
| network | `pet.gallery` | call:Qn.request | `dist/assets/main-DiDP7Pay.js` |
| network | `pet.thumb` | call:Qn.request | `dist/assets/main-DiDP7Pay.js` |
| network | `plugin` | call:e.get | `dist/assets/plugin-catalog-install-C1AdNq0R.js` |
| network | `ppage` | call:e.get | `dist/assets/plugin-catalog-install-C1AdNq0R.js` |
| network | `profile` | call:e.get | `dist/assets/capabilities-BScBjxv6.js` |
| network | `profile` | call:pageParams.delete | `dist/electron-main.mjs` |
| network | `profiles.configure` | call:Qn.request | `dist/assets/main-DiDP7Pay.js` |
| network | `profiles.configure` | call:t.request | `dist/assets/profile-ops-D5E8MN4Q.js` |
| network | `profiles.describe` | call:Qn.request | `dist/assets/main-DiDP7Pay.js` |
| network | `profiles.get_asset` | call:e.request | `dist/assets/main-DiDP7Pay.js` |
| network | `profiles.list` | call:t.request | `dist/assets/profile-ops-D5E8MN4Q.js` |
| network | `profiles.list` | call:e.request | `dist/assets/main-DiDP7Pay.js` |
| network | `profiles.set_asset` | call:t.request | `dist/assets/profile-ops-D5E8MN4Q.js` |
| network | `projects.list` | call:n.request | `dist/assets/projects-Bm0zIBND.js` |
| network | `prompt.submit` | call:request | `dist/assets/actions-BthSvD2h.js` |
| network | `range` | call:headers.get | `dist/electron-main.mjs` |
| network | `receiverProtocol` | call:fields.get | `dist/electron-main.mjs` |
| network | `recents_exclude` | call:searchParams.get | `dist/electron-main.mjs` |
| network | `recents_profile` | call:searchParams.get | `dist/electron-main.mjs` |
| network | `rename` | call:i.get | `dist/assets/capabilities-BScBjxv6.js` |
| network | `schema` | call:get | `dist/electron-main.mjs` |
| network | `selected-roster-bot-v1` | call:e.storage.get | `dist/assets/main-DiDP7Pay.js` |
| network | `server` | call:i.get | `dist/assets/capabilities-BScBjxv6.js` |
| network | `session.events.since` | call:request | `dist/assets/storage-C0O6CN6B.js` |
| network | `session.resume` | call:request | `dist/assets/actions-BthSvD2h.js` |
| network | `session.rewind` | call:request | `dist/assets/actions-BthSvD2h.js` |
| network | `setting` | call:t.get | `dist/assets/subpages-BJ_HnitB.js` |
| network | `skills.manage` | call:Qn.request | `dist/assets/main-DiDP7Pay.js` |
| network | `stroke` | call:t.get | `dist/assets/BGW36YJW-9TlwiXvl.js` |
| network | `tab` | call:t.get | `dist/assets/settings-CT4HNewd.js` |
| network | `tool` | call:i.get | `dist/assets/capabilities-BScBjxv6.js` |
| network | `variant` | call:fields.get | `dist/electron-main.mjs` |
| network | `W` | call:_widthCache.get | `dist/assets/main-DiDP7Pay.js` |
| network | `wake.feed` | call:e.request | `dist/assets/main-DiDP7Pay.js` |
| network | `wake.pause` | call:request | `dist/assets/main-DiDP7Pay.js` |
| route | `/StatusNotifierWatcher` | property:path | `dist/electron-main.mjs` |
| route | `o` | property:path | `dist/electron-main.mjs` |

## Storage

| namespace | key | mechanism |
|---|---|---|
| local-storage | `call:localStorage.removeItem` | call:localStorage.removeItem |
| local-storage | `call:localStorage.removeItem` | call:localStorage.removeItem |
| local-storage | `call:localStorage.setItem` | call:localStorage.setItem |
| local-storage | `call:window.localStorage.getItem` | call:window.localStorage.getItem |
| local-storage | `call:window.localStorage.getItem` | call:window.localStorage.getItem |
| local-storage | `call:window.localStorage.getItem` | call:window.localStorage.getItem |
| local-storage | `call:window.localStorage.getItem` | call:window.localStorage.getItem |
| local-storage | `call:window.localStorage.getItem` | call:window.localStorage.getItem |
| local-storage | `call:window.localStorage.getItem` | call:window.localStorage.getItem |
| local-storage | `call:window.localStorage.getItem` | call:window.localStorage.getItem |
| local-storage | `call:window.localStorage.getItem` | call:window.localStorage.getItem |
| local-storage | `call:window.localStorage.getItem` | call:window.localStorage.getItem |
| local-storage | `call:window.localStorage.key` | call:window.localStorage.key |
| local-storage | `call:window.localStorage.key` | call:window.localStorage.key |
| local-storage | `call:window.localStorage.key` | call:window.localStorage.key |
| local-storage | `call:window.localStorage.removeItem` | call:window.localStorage.removeItem |
| local-storage | `call:window.localStorage.removeItem` | call:window.localStorage.removeItem |
| local-storage | `call:window.localStorage.removeItem` | call:window.localStorage.removeItem |
| local-storage | `call:window.localStorage.removeItem` | call:window.localStorage.removeItem |
| local-storage | `call:window.localStorage.removeItem` | call:window.localStorage.removeItem |
| local-storage | `call:window.localStorage.removeItem` | call:window.localStorage.removeItem |
| local-storage | `call:window.localStorage.setItem` | call:window.localStorage.setItem |
| local-storage | `call:window.localStorage.setItem` | call:window.localStorage.setItem |
| local-storage | `call:window.localStorage.setItem` | call:window.localStorage.setItem |
| local-storage | `call:window.localStorage.setItem` | call:window.localStorage.setItem |
| local-storage | `call:window.localStorage.setItem` | call:window.localStorage.setItem |
| local-storage | `call:window.localStorage.setItem` | call:window.localStorage.setItem |
| local-storage | `call:window.localStorage.setItem` | call:window.localStorage.setItem |
| local-storage | `call:window.localStorage.setItem` | call:window.localStorage.setItem |
| local-storage | `desktop.settings.keys.show_advanced` | call:window.localStorage.removeItem |
| local-storage | `hermes-boot-background` | call:window.localStorage.setItem |
| local-storage | `hermes-boot-color-scheme` | call:window.localStorage.setItem |
| local-storage | `hermes-boot-palette` | call:localStorage.getItem |
| local-storage | `hermes:composer-drafts:v4` | call:window.localStorage.getItem |
| session-storage | `call:sessionStorage.getItem` | call:sessionStorage.getItem |
| session-storage | `call:window.sessionStorage.getItem` | call:window.sessionStorage.getItem |
| session-storage | `call:window.sessionStorage.getItem` | call:window.sessionStorage.getItem |
| session-storage | `call:window.sessionStorage.setItem` | call:window.sessionStorage.setItem |
| session-storage | `call:window.sessionStorage.setItem` | call:window.sessionStorage.setItem |
| session-storage | `hermes.desktop.previewAnnotate.windowId` | call:window.sessionStorage.getItem |

## Largest files

| path | bytes | kind |
|---|---|---|
| `` | 8,838,069 |  |
| `dist/emojibase/en/data.json` | 735,588 | json |
| `dist/renderer-manifest.json` | 383,210 | json |
| `dist/emojibase/en/shortcodes/emojibase.json` | 157,822 | json |
| `dist/emojibase/en/messages.json` | 6,499 | json |
| `package.json` | 3,107 | package-json |
| `dist/index.html` | 2,937 | html |
| `dist/node_modules/get-windows/package.json` | 1,547 | package-json |
| `assets/icon.icon/icon.json` | 1,408 | json |
| `dist/node_modules/node-pty/package.json` | 915 | package-json |
| `dist/hermes-build.json` | 913 | json |
