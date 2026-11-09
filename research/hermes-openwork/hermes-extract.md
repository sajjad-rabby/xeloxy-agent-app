# app.asar: REA evidence extract

- evidence id: `ev_f16f1af5dd5d498f5cc129cb560e7a4c0a5ff3c346e5fa3bf34404830b8f31f4`
- provider: REA JavaScript application analyzer 1
- format: asar
- root sha256: `ee2217011e79985a45d01eedfd8dc941803b172da1092dc2a9f420ad12a20120`
- local path: `C:\Users\Sajjad\AppData\Local\hermes\hermes-agent\apps\desktop\release\win-unpacked\resources\app.asar`
- graph nodes: 11456
- inventory manifest: `agm_24b4c42634d4190bd890d9beabbc33cd04b2f1e25cdbd1d551bcf31552932cba`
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

## Electron entrypoint

- declared `dist/index.html`, resolved `dist/index.html`, status resolved

## IPC channels (278)

| channel | sides | modes | source |
|---|---|---|---|
| `hermes:active-work` | main | listen, on | `dist/electron-main.mjs` |
| `hermes:agents:roster` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:ambient:claim` | main | handle | `dist/electron-main.mjs` |
| `hermes:api` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:app:relaunch` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:backend-exit` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:backend:recycle` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:boot-progress` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:boot-progress:get` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:bootstrap:cancel` | main | handle | `dist/electron-main.mjs` |
| `hermes:bootstrap:continue-local` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:bootstrap:event` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:bootstrap:get` | main | handle | `dist/electron-main.mjs` |
| `hermes:bootstrap:repair` | main | handle | `dist/electron-main.mjs` |
| `hermes:bootstrap:reset` | main | handle | `dist/electron-main.mjs` |
| `hermes:browser-popout:closed` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:capturePreview` | main | handle | `dist/electron-main.mjs` |
| `hermes:close-preview-requested` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:cloud:agent-sign-in` | main | handle | `dist/electron-main.mjs` |
| `hermes:cloud:discover` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:cloud:login` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:cloud:logout` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:cloud:status` | main | handle | `dist/electron-main.mjs` |
| `hermes:connection` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:connection-config:apply` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:connection-config:get` | main | handle | `dist/electron-main.mjs` |
| `hermes:connection-config:oauth-login` | main | handle | `dist/electron-main.mjs` |
| `hermes:connection-config:oauth-logout` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:connection-config:probe` | main | handle | `dist/electron-main.mjs` |
| `hermes:connection-config:save` | main | handle | `dist/electron-main.mjs` |
| `hermes:connection-config:test` | main | handle | `dist/electron-main.mjs` |
| `hermes:connection:active-route` | main | listen, on | `dist/electron-main.mjs` |
| `hermes:connection:applied` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:connection:for` | main | handle | `dist/electron-main.mjs` |
| `hermes:connection:revalidate` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:connections:changed` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:connections:list` | main | handle | `dist/electron-main.mjs` |
| `hermes:connections:remove` | main | handle | `dist/electron-main.mjs` |
| `hermes:connections:save` | main | handle | `dist/electron-main.mjs` |
| `hermes:connections:set-last-used` | main | handle | `dist/electron-main.mjs` |
| `hermes:connections:set-launch-mode` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:connections:set-primary` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:connections:test` | main | handle | `dist/electron-main.mjs` |
| `hermes:connections:update-all` | main | handle | `dist/electron-main.mjs` |
| `hermes:connections:update-managed` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:context-menu-spellcheck` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:context-menu:copy-image` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:context-menu:edit` | main | handle | `dist/electron-main.mjs` |
| `hermes:context-menu:guest-add-word` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:context-menu:spellcheck` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:data-url-read-max:get` | main | handle | `dist/electron-main.mjs` |
| `hermes:data-url-read-max:set` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:deep-link` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:deep-link-ready` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:desktop-metrics:crash:ack` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:desktop-metrics:crash:take` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:desktop-metrics:set-enabled` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:devtools:disable-f12` | main, renderer | listen, on, send | `dist/electron-main.mjs` |
| `hermes:embed-host:origin` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:external-open-failed` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:f12-shortcut` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:f12ShortcutActive` | main | listen, on | `dist/electron-main.mjs` |
| `hermes:feature-flags` | main | listen, on | `dist/electron-main.mjs` |
| `hermes:fetchLinkTitle` | main | handle | `dist/electron-main.mjs` |
| `hermes:find-in-page` | main | handle | `dist/electron-main.mjs` |
| `hermes:focus-session` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:found-in-page` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:freeTierChallenge:run` | main | handle | `dist/electron-main.mjs` |
| `hermes:fs:desktopPluginsRoot` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:fs:gitRoot` | main | handle | `dist/electron-main.mjs` |
| `hermes:fs:logsRoot` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:fs:openDir` | main | handle | `dist/electron-main.mjs` |
| `hermes:fs:readDir` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:fs:reconcileDesktopPlugins` | main | handle | `dist/electron-main.mjs` |
| `hermes:fs:rename` | main | handle | `dist/electron-main.mjs` |
| `hermes:fs:reveal` | main | handle | `dist/electron-main.mjs` |
| `hermes:fs:trash` | main | handle | `dist/electron-main.mjs` |
| `hermes:fs:writeText` | main | handle | `dist/electron-main.mjs` |
| `hermes:gateway:ws-url` | main | handle | `dist/electron-main.mjs` |
| `hermes:gateway:ws-url-for` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:get-remote-display-reason` | main | handle | `dist/electron-main.mjs` |
| `hermes:git:baseBranchList` | main | handle | `dist/electron-main.mjs` |
| `hermes:git:branchList` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:git:branchSwitch` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:git:fileDiff` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:git:repoStatus` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:git:review:commit` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:git:review:commitContext` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:git:review:createPr` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:git:review:diff` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:git:review:list` | main | handle | `dist/electron-main.mjs` |
| `hermes:git:review:prList` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:git:review:push` | main | handle | `dist/electron-main.mjs` |
| `hermes:git:review:revert` | main | handle | `dist/electron-main.mjs` |
| `hermes:git:review:revParse` | main | handle | `dist/electron-main.mjs` |
| `hermes:git:review:shipInfo` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:git:review:stage` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:git:review:unstage` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:git:scanRepos` | main | handle | `dist/electron-main.mjs` |
| `hermes:git:worktreeAdd` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:git:worktreeList` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:git:worktreeRemove` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:hud-modifier:permission` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:hud-modifier:settings:get` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:hud-modifier:settings:set` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:hud-modifier:status` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:hud:begin-move` | main | listen, on | `dist/electron-main.mjs` |
| `hermes:hud:changed` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:hud:close` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:hud:cursor` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:hud:end-move` | renderer, main | send, listen, on | `dist/electron-preload.js` |
| `hermes:hud:frost` | main | handle | `dist/electron-main.mjs` |
| `hermes:hud:game-overlay` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:hud:goto` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:hud:ignore-mouse` | renderer, main | send, listen, on | `dist/electron-preload.js` |
| `hermes:hud:move-by` | main, renderer | listen, on, send | `dist/electron-main.mjs` |
| `hermes:hud:native-drag` | main | listen, on | `dist/electron-main.mjs` |
| `hermes:hud:open` | main | handle | `dist/electron-main.mjs` |
| `hermes:hud:reset-layout` | main | handle | `dist/electron-main.mjs` |
| `hermes:hud:session` | main, renderer | listen, on, send | `dist/electron-main.mjs` |
| `hermes:hud:set-bounds` | main | listen, on | `dist/electron-main.mjs` |
| `hermes:hud:windowing` | main | listen, on | `dist/electron-main.mjs` |
| `hermes:hud:workspace-transfer` | main | listen, on | `dist/electron-main.mjs` |
| `hermes:keep-awake` | main | listen, on | `dist/electron-main.mjs` |
| `hermes:keep-awake-offer` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:local-backend:probe` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:logs:recent` | main | handle | `dist/electron-main.mjs` |
| `hermes:logs:renderer-error` | main | listen, on | `dist/electron-main.mjs` |
| `hermes:logs:renderer-line` | renderer, main | send, listen, on | `dist/electron-preload.js` |
| `hermes:logs:reveal` | main | handle | `dist/electron-main.mjs` |
| `hermes:machine:profile` | main | handle | `dist/electron-main.mjs` |
| `hermes:mcp-oauth:cancel` | main | handle | `dist/electron-main.mjs` |
| `hermes:mcp-oauth:listen` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:mcp-oauth:wait` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:minimize-to-tray:changed` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:minimize-to-tray:get` | main | handle | `dist/electron-main.mjs` |
| `hermes:minimize-to-tray:set` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:native-theme` | main | listen, on | `dist/electron-main.mjs` |
| `hermes:normalizePreviewTarget` | main | handle | `dist/electron-main.mjs` |
| `hermes:notification-action` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:notification-activate` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:notify` | main | handle | `dist/electron-main.mjs` |
| `hermes:open-find-bar` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:open-folder-requested` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:open-updates` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:openExternal` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:openPreviewInBrowser` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:pet-overlay:close` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:pet-overlay:control` | renderer, main | listen, on | `dist/electron-preload.js` |
| `hermes:pet-overlay:ignore-mouse` | main | listen, on | `dist/electron-main.mjs` |
| `hermes:pet-overlay:open` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:pet-overlay:set-bounds` | main, renderer | listen, on, send | `dist/electron-main.mjs` |
| `hermes:pet-overlay:set-focusable` | main, renderer | listen, on, send | `dist/electron-main.mjs` |
| `hermes:pet-overlay:state` | renderer, main | listen, on | `dist/electron-preload.js` |
| `hermes:plugin-profile-routes` | main | handle | `dist/electron-main.mjs` |
| `hermes:plugin:installDesktop` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:plugin:probe` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:plugin:removeDesktop` | main | handle | `dist/electron-main.mjs` |
| `hermes:plugin:ws-url` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:pluginFiles:changed` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:pluginFiles:grants` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:pluginFiles:op` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:pluginFiles:request` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:pluginFiles:revoke` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:power-battery` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:power-battery:get` | main | handle | `dist/electron-main.mjs` |
| `hermes:power-resume` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:prepared-submissions:compare-and-set` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:prepared-submissions:read` | main | handle | `dist/electron-main.mjs` |
| `hermes:prepared-submissions:update` | main | handle | `dist/electron-main.mjs` |
| `hermes:preview-file-changed` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:preview-guest-activity:begin` | main | handle | `dist/electron-main.mjs` |
| `hermes:preview-guest-activity:end` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:preview-guest-activity:script` | main | handle | `dist/electron-main.mjs` |
| `hermes:preview-guest-hidden` | main | listen, on | `dist/electron-main.mjs` |
| `hermes:preview-nav` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:preview:reach` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:previewShortcutActive` | renderer, main | send, listen, on | `dist/electron-preload.js` |
| `hermes:profile:connections:import` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:profile:connections:remember` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:profile:default:changed` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:profile:default:get` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:profile:default:set` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:profile:get` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:profile:remember` | main | handle | `dist/electron-main.mjs` |
| `hermes:profile:set` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:quick-entry:ack` | main | listen, on | `dist/electron-main.mjs` |
| `hermes:quick-entry:dismiss` | main | listen, on | `dist/electron-main.mjs` |
| `hermes:quick-entry:late-result` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:quick-entry:settings:get` | main | handle | `dist/electron-main.mjs` |
| `hermes:quick-entry:settings:set` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:quick-entry:shown` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:quick-entry:state` | renderer, main | listen, on | `dist/electron-preload.js` |
| `hermes:quick-entry:submit` | main, renderer | handle, listen, on | `dist/electron-main.mjs` |
| `hermes:readClipboard` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:readFileDataUrl` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:readFileDataUrlForAttach` | main | handle | `dist/electron-main.mjs` |
| `hermes:readFileText` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:readPluginSource` | main | handle | `dist/electron-main.mjs` |
| `hermes:requestMicrophoneAccess` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:resolveFavicon` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:saveClipboardImage` | main | handle | `dist/electron-main.mjs` |
| `hermes:saveGatewayFile` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:saveImageBuffer` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:saveImageFromUrl` | main | handle | `dist/electron-main.mjs` |
| `hermes:savePastedText` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:saveTextFileAs` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:screenshot:capture` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:screenshot:permission` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:screenshot:settings:get` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:screenshot:settings:set` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:screenshot:status` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:screenshot:subscribe` | main, renderer | listen, on, send | `dist/electron-main.mjs` |
| `hermes:secret-storage:get` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:secret-storage:set` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:selectPaths` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:selectSavePath` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:setting:defaultProjectDir:get` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:setting:defaultProjectDir:pick` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:setting:defaultProjectDir:set` | main | handle | `dist/electron-main.mjs` |
| `hermes:skin:local` | renderer | send, send-sync | `dist/electron-preload.js` |
| `hermes:spellcheck:dictionary` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:ssh-config:hosts` | main | handle | `dist/electron-main.mjs` |
| `hermes:ssh-config:resolve` | main | handle | `dist/electron-main.mjs` |
| `hermes:startup-latency:claim` | main | handle | `dist/electron-main.mjs` |
| `hermes:stop-find-in-page` | main | handle | `dist/electron-main.mjs` |
| `hermes:stopPreviewFileWatch` | main | handle | `dist/electron-main.mjs` |
| `hermes:stream-work-ready` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:stream-work-wake` | renderer | send | `dist/electron-preload.js` |
| `hermes:sync-status` | main | handle | `dist/electron-main.mjs` |
| `hermes:terminal:attach` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:terminal:cwd` | main | handle | `dist/electron-main.mjs` |
| `hermes:terminal:dispose` | main | handle | `dist/electron-main.mjs` |
| `hermes:terminal:resize` | main | handle | `dist/electron-main.mjs` |
| `hermes:terminal:start` | main | handle | `dist/electron-main.mjs` |
| `hermes:terminal:write` | main | handle | `dist/electron-main.mjs` |
| `hermes:titlebar-theme` | renderer, main | send, listen, on | `dist/electron-preload.js` |
| `hermes:translucency` | main | listen, on | `dist/electron-main.mjs` |
| `hermes:translucency:support` | main | listen, on | `dist/electron-main.mjs` |
| `hermes:ui-preferences:changed` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:ui-preferences:read` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:ui-preferences:snapshot` | renderer | send, send-sync | `dist/electron-preload.js` |
| `hermes:ui-preferences:write` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:uninstall:openAppsSettings` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:uninstall:run` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:uninstall:summary` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:update-hold:quit` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:update-hold:recheck` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:update-hold:start-anyway` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:updates:apply` | main | handle | `dist/electron-main.mjs` |
| `hermes:updates:channel:set` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:updates:check` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:updates:metric:ack` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:updates:metric:pending` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:updates:metric:take` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:updates:progress` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:version` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:vscode-theme:fetch` | main | handle | `dist/electron-main.mjs` |
| `hermes:vscode-theme:search` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:wake-indicator:get` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:wake-indicator:set` | main | listen, on | `dist/electron-main.mjs` |
| `hermes:wake-indicator:state` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:watchDirectory` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:watchPreviewFile` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:window-control` | renderer | send | `dist/electron-preload.js` |
| `hermes:window-state-changed` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:window:openBrowser` | main | handle | `dist/electron-main.mjs` |
| `hermes:window:openInstance` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:window:openInTerminal` | main | handle | `dist/electron-main.mjs` |
| `hermes:window:openSession` | main | handle | `dist/electron-main.mjs` |
| `hermes:window:readBelow` | main, renderer | handle, invoke | `dist/electron-main.mjs` |
| `hermes:window:relay` | renderer | send, listen, on | `dist/electron-preload.js` |
| `hermes:window:size` | main | listen, on | `dist/electron-main.mjs` |
| `hermes:workspace:sanitize` | main | handle | `dist/electron-main.mjs` |
| `hermes:writeClipboard` | renderer | invoke | `dist/electron-preload.js` |
| `hermes:zoom:changed` | renderer | listen, on | `dist/electron-preload.js` |
| `hermes:zoom:get` | renderer, main | invoke, handle | `dist/electron-preload.js` |
| `hermes:zoom:set-percent` | main | listen, on | `dist/electron-main.mjs` |

## Context bridge API: `hermesDesktop` (main)

320 members:

- `api`
- `applyConnectionConfig`
- `assumeFreshInstall`
- `beginPreviewGuestActivity`
- `cancelBootstrap`
- `capturePreview`
- `chatOnboarding`
- `chatOnboarding.size`
- `claimAmbientCue`
- `claimStartupLatency`
- `cloud`
- `cloud.agentSignIn`
- `cloud.discover`
- `cloud.login`
- `cloud.logout`
- `cloud.status`
- `connections`
- `connections.list`
- `connections.onChanged`
- `connections.remove`
- `connections.save`
- `connections.setLastUsed`
- `connections.setLaunchMode`
- `connections.setPrimary`
- `connections.test`
- `connections.updateAll`
- `connections.updateManaged`
- `contextMenuCopyImage`
- `contextMenuEdit`
- `contextMenuGuestAddWord`
- `contextMenuSpellcheck`
- `continueBootstrapLocal`
- `dataUrlReadMax`
- `dataUrlReadMax.get`
- `dataUrlReadMax.set`
- `desktopMetrics`
- `desktopMetrics.ackRendererCrashes`
- `desktopMetrics.setEnabled`
- `desktopMetrics.takeRendererCrashes`
- `desktopPluginsRoot`
- `endPreviewGuestActivity`
- `executePreviewGuestScript`
- `fetchLinkTitle`
- `findInPage`
- `freeTierChallenge`
- `freeTierChallenge.run`
- `getAgentRoster`
- `getBootProgress`
- `getBootstrapState`
- `getConnection`
- `getConnectionConfig`
- `getConnectionFor`
- `getEmbedHostOrigin`
- `getGatewayWsUrl`
- `getGatewayWsUrlFor`
- `getMachineProfile`
- `getOnBattery`
- `getPathForFile`
- `getPluginWsUrl`
- `getProfileRoutes`
- `getRecentLogs`
- `getRemoteDisplayReason`
- `getSecretStorageEncryption`
- `getVersion`
- `git`
- `git.baseBranchList`
- `git.branchList`
- `git.branchSwitch`
- `git.fileDiff`
- `git.repoStatus`
- `git.review`
- `git.review.commit`
- `git.review.commitContext`
- `git.review.createPr`
- `git.review.diff`
- `git.review.list`
- `git.review.prList`
- `git.review.push`
- `git.review.revParse`
- `git.review.revert`
- `git.review.shipInfo`
- `git.review.stage`
- `git.review.unstage`
- `git.scanRepos`
- `git.worktreeAdd`
- `git.worktreeList`
- `git.worktreeRemove`
- `gitRoot`
- `glassSupported`
- `hud`
- `hud.beginMove`
- `hud.close`
- `hud.endMove`
- `hud.moveBy`
- `hud.nativeDrag`
- `hud.onChanged`
- `hud.onCursor`
- `hud.onGameOverlay`
- `hud.onGoto`
- `hud.open`
- `hud.resetLayout`
- `hud.setBounds`
- `hud.setFrost`
- `hud.setIgnoreMouse`
- `hud.setSession`
- `hud.setWorkspaceTransfer`
- `hud.windowing`
- `hud.windowing.clientPlacement`
- `hud.windowing.controlDrag`
- `hud.windowing.nativeDrag`
- `hud.windowing.solid`
- `hud.windowing.workspaceTransfer`
- `hudModifier`
- `hudModifier.getSettings`
- `hudModifier.onStatus`
- `hudModifier.openPermissionSettings`
- `hudModifier.setEnabled`
- `installDesktopPlugin`
- `localModelsEnabled`
- `localSkin`
- `logLine`
- `logsRoot`
- `mcpOauth`
- `mcpOauth.cancel`
- `mcpOauth.listen`
- `mcpOauth.wait`
- `minimizeToTray`
- `minimizeToTray.get`
- `minimizeToTray.onChanged`
- `minimizeToTray.set`
- `normalizePreviewTarget`
- `notify`
- `oauthLoginConnectionConfig`
- `oauthLogoutConnectionConfig`
- `onBackendExit`
- `onBatteryChanged`
- `onBootProgress`
- `onBootstrapEvent`
- `onBrowserPopoutClosed`
- `onClosePreviewRequested`
- `onConnectionApplied`
- `onContextMenuSpellcheck`
- `onDeepLink`
- `onExternalOpenFailed`
- `onF12Shortcut`
- `onFocusSession`
- `onFoundInPage`
- `onKeepAwakeOffer`
- `onNotificationAction`
- `onNotificationActivate`
- `onOpenFindBarRequested`
- `onOpenFolderRequested`
- `onOpenUpdatesRequested`
- `onPowerResume`
- `onPreviewFileChanged`
- `onPreviewNav`
- `onStreamWorkWake`
- `onWindowStateChanged`
- `openBrowserWindow`
- `openDir`
- `openExternal`
- `openPreviewInBrowser`
- `openSessionInTerminal`
- `openSessionWindow`
- `openWindow`
- `petOverlay`
- `petOverlay.close`
- `petOverlay.control`
- `petOverlay.onControl`
- `petOverlay.onState`
- `petOverlay.open`
- `petOverlay.pushState`
- `petOverlay.setBounds`
- `petOverlay.setFocusable`
- `petOverlay.setIgnoreMouse`
- `pluginFiles`
- `pluginFiles.grants`
- `pluginFiles.onChanged`
- `pluginFiles.op`
- `pluginFiles.request`
- `pluginFiles.revoke`
- `preparedSubmissions`
- `preparedSubmissions.compareAndSet`
- `preparedSubmissions.read`
- `preparedSubmissions.update`
- `probeConnectionConfig`
- `probeLocalBackend`
- `probePluginRepo`
- `profile`
- `profile.get`
- `profile.getDefault`
- `profile.importConnections`
- `profile.onDefaultChanged`
- `profile.remember`
- `profile.rememberConnection`
- `profile.set`
- `profile.setDefault`
- `quickEntry`
- `quickEntry.ackSubmit`
- `quickEntry.dismiss`
- `quickEntry.getSettings`
- `quickEntry.onLateResult`
- `quickEntry.onShown`
- `quickEntry.onState`
- `quickEntry.onSubmit`
- `quickEntry.pushState`
- `quickEntry.setSettings`
- `quickEntry.submit`
- `reachPreviewUrl`
- `readClipboard`
- `readDir`
- `readFileDataUrl`
- `readFileDataUrlForAttach`
- `readFileText`
- `readPluginSource`
- `readWindowBelow`
- `reconcileDesktopPlugins`
- `reconcileDesktopPluginsReport`
- `recycleBackend`
- `relaunchApp`
- `removeDesktopPlugin`
- `renamePath`
- `repairBootstrap`
- `reportRendererError`
- `requestMicrophoneAccess`
- `resetBootstrap`
- `resolveFavicon`
- `revalidateConnection`
- `revealLogs`
- `revealPath`
- `sanitizeWorkspaceCwd`
- `saveClipboardImage`
- `saveConnectionConfig`
- `saveGatewayFile`
- `saveImageBuffer`
- `saveImageFromUrl`
- `savePastedText`
- `saveTextFileAs`
- `scheduleStreamWorkWake`
- `screenshot`
- `selectPaths`
- `selectSavePath`
- `setActiveConnectionRoute`
- `setActiveWork`
- `setDisableF12`
- `setF12ShortcutActive`
- `setKeepAwake`
- `setNativeTheme`
- `setPreviewGuestHidden`
- `setPreviewShortcutActive`
- `setSecretStorageEncryption`
- `setTitleBarTheme`
- `setTranslucency`
- `settings`
- `settings.getDefaultProjectDir`
- `settings.pickDefaultProjectDir`
- `settings.setDefaultProjectDir`
- `signalDeepLinkReady`
- `spellcheckDictionary`
- `sshConfigHosts`
- `sshResolveHost`
- `stopFindInPage`
- `stopPreviewFileWatch`
- `terminal`
- `terminal.attach`
- `terminal.cwd`
- `terminal.dispose`
- `terminal.onData`
- `terminal.onExit`
- `terminal.resize`
- `terminal.start`
- `terminal.write`
- `testConnectionConfig`
- `themes`
- `themes.fetchMarketplace`
- `themes.searchMarketplace`
- `translucencySupported`
- `trashPath`
- `uiPreferences`
- `uiPreferences.onChanged`
- `uiPreferences.read`
- `uiPreferences.snapshot`
- `uiPreferences.write`
- `uninstall`
- `uninstall.openAppsSettings`
- `uninstall.run`
- `uninstall.summary`
- `updateHold`
- `updateHold.quit`
- `updateHold.recheck`
- `updateHold.startAnyway`
- `updates`
- `updates.ackPendingRun`
- `updates.apply`
- `updates.check`
- `updates.onPendingRun`
- `updates.onProgress`
- `updates.setChannel`
- `updates.takePendingRun`
- `wakeIndicator`
- `wakeIndicator.getState`
- `wakeIndicator.onState`
- `wakeIndicator.setState`
- `watchDirectory`
- `watchPreviewFile`
- `windowControls`
- `windowControls.close`
- `windowControls.custom`
- `windowControls.minimize`
- `windowControls.toggleMaximize`
- `windowRelay`
- `windowRelay.onMessage`
- `windowRelay.send`
- `writeClipboard`
- `writeTextFile`
- `zoom`
- `zoom.factor`
- `zoom.get`
- `zoom.onChanged`
- `zoom.setPercent`

## Storage keys (6)

| namespace | key | mechanism |
|---|---|---|
| local-storage | `desktop.settings.keys.show_advanced` | call:window.localStorage.removeItem |
| local-storage | `hermes-boot-background` | call:window.localStorage.setItem |
| local-storage | `hermes-boot-color-scheme` | call:window.localStorage.setItem |
| local-storage | `hermes-boot-palette` | call:localStorage.getItem |
| local-storage | `hermes:composer-drafts:v4` | call:window.localStorage.getItem |
| session-storage | `hermes.desktop.previewAnnotate.windowId` | call:window.sessionStorage.getItem |

## URL and path endpoints (4)

| key | mechanism | source |
|---|---|---|
| `./emojibase/en/data.json` | call:fetch | `dist/assets/main-DiDP7Pay.js` |
| `./emojibase/en/shortcodes/emojibase.json` | call:fetch | `dist/assets/main-DiDP7Pay.js` |
| `/StatusNotifierWatcher` | property:path | `dist/electron-main.mjs` |
| `extension/package.json` | call:records.get | `dist/electron-main.mjs` |

## Packages (3)

| name | version | path |
|---|---|---|
| get-windows | 9.3.0 | `dist/node_modules/get-windows/package.json` |
| Hermes | 0.0.0 | `package.json` |
| node-pty | 1.1.0 | `dist/node_modules/node-pty/package.json` |

## Native addons (4)

- `dist/node_modules/node-pty/prebuilds/win32-x64/conpty.node` (312,320 bytes)
- `dist/node_modules/node-pty/prebuilds/win32-x64/pty.node` (303,104 bytes)
- `dist/node_modules/get-windows/lib/binding/napi-9-win32-unknown-x64/node-get-windows.node` (160,768 bytes)
- `dist/node_modules/node-pty/prebuilds/win32-x64/conpty_console_list.node` (134,656 bytes)

## Browser windows (11)

- `dist/electron-main.mjs`, options object-literal, preload none
- `dist/electron-main.mjs`, options object-literal, preload none
- `dist/electron-main.mjs`, options object-literal, preload none
- `dist/electron-main.mjs`, options object-literal, preload none
- `dist/electron-main.mjs`, options dynamic, preload none
- `dist/electron-main.mjs`, options object-literal, preload none
- `dist/electron-main.mjs`, options object-literal, preload none
- `dist/electron-main.mjs`, options dynamic, preload none
- `dist/electron-main.mjs`, options object-literal, preload none
- `dist/electron-main.mjs`, options object-literal, preload none
- `dist/electron-main.mjs`, options object-literal, preload none
