# Third party notices

Date: 2026-11-26
Revision: `5e09539` (branch `wip/phase0-2026-11-07`)
Directive: *XELOXY Post-Build Audit, Workspace Expansion & Upgrade Directive* section 23

## XELOXY

XELOXY is MIT licensed. The full text is in `LICENSE` at the root of the
repository.

```
MIT License

Copyright (c) 2026 XELOXY
```

## Rust dependencies

The workspace depends on the following crates directly. Each is used under its
own licence, and the licence text travels with the crate in the Cargo registry
cache.

| Crate | Version | Licence |
|---|---|---|
| anyhow | 1.0.104 | MIT OR Apache-2.0 |
| axum | 0.8.9 | MIT |
| base64 | 0.22.1 | MIT OR Apache-2.0 |
| chrono | 0.4.45 | MIT OR Apache-2.0 |
| clap | 4.6.7 | MIT OR Apache-2.0 |
| dirs | 7.0.0 | MIT OR Apache-2.0 |
| futures-util | 0.3.34 | MIT OR Apache-2.0 |
| getrandom | 0.3.4 | MIT OR Apache-2.0 |
| iced-x86 | 1.22.0 | MIT |
| image | 0.25.10 | MIT OR Apache-2.0 |
| notify-rust | 4.19.0 | MIT OR Apache-2.0 |
| object | 0.41.0 | Apache-2.0 OR MIT |
| once_cell | 1.21.4 | MIT OR Apache-2.0 |
| raw-window-handle | 0.6.2 | MIT OR Apache-2.0 OR Zlib |
| redb | 2.6.4 | MIT OR Apache-2.0 |
| reqwest | 0.13.5 | MIT OR Apache-2.0 |
| rfd | 0.18.0 | MIT |
| rig | 0.46.0 | MIT |
| rustfft | 6.4.1 | MIT OR Apache-2.0 |
| serde | 1.0.229 | MIT OR Apache-2.0 |
| serde_json | 1.0.154 | MIT OR Apache-2.0 |
| sha2 | 0.10.9 | MIT OR Apache-2.0 |
| sysinfo | 0.33.1 | MIT |
| tauri | 2.12.5 | Apache-2.0 OR MIT |
| tauri-build | 2.7.4 | Apache-2.0 OR MIT |
| tempfile | 3.27.0 | MIT OR Apache-2.0 |
| thiserror | 2.0.21 | MIT OR Apache-2.0 |
| tokio | 1.54.1 | MIT |
| tokio-util | 0.7.20 | MIT |
| tower | 0.5.3 | MIT |
| tower-http | 0.6.11 | MIT |
| tracing | 0.1.44 | MIT |
| tracing-subscriber | 0.3.23 | MIT |
| url | 2.5.9 | MIT OR Apache-2.0 |
| uuid | 1.29.0 | Apache-2.0 OR MIT |
| windows | 0.57.0 | MIT OR Apache-2.0 |
| winreg | 0.56.0 | MIT |

The current working-tree lock resolves 37 direct registry crates at the
versions shown above. `Cargo.lock` pins the complete graph.

Rig is the second engine's framework. It is MIT licensed,
`Copyright (c) 2024 Playgrounds Analytics Inc.`, from
`https://github.com/0xPlaygrounds/rig`. The `rig`, `rig-core` and `rig-agent`
crates are all under that licence.

The transitive dependencies are pinned in `Cargo.lock` and carry their own
licences. The complete set can be regenerated at any time:
```powershell
python tools/security/make-sbom.py
```

The other individual licences named by expressions in that set are 0BSD,
Apache-2.0 WITH LLVM-exception, BSD-2-Clause, BSD-3-Clause, BSL-1.0, CC0-1.0,
CDLA-Permissive-2.0, ISC, LGPL-2.1-or-later, MIT-0, MPL-2.0, NCSA,
Unicode-3.0, Unlicense and Zlib. They are permissive, public-domain or
copyleft licences that apply to the library rather than to the work built on
it.

## Vendored assets

### Three.js

`crates/xeloxy-ui/src/assets/vendor/three.module.js` is Three.js revision 160,
MIT licensed. The licence header is embedded in the file itself:

```
/**
 * @license
 * Copyright 2010-2023 Three.js Authors
 * SPDX-License-Identifier: MIT
 */
```

The same applies to the ten addon files under
`crates/xeloxy-ui/src/assets/vendor/three/addons/`: the postprocessing passes
(`EffectComposer`, `MaskPass`, `OutputPass`, `Pass`, `RenderPass`, `ShaderPass`,
`UnrealBloomPass`) and the shaders (`CopyShader`, `LuminosityHighPassShader`,
`OutputShader`).

Three.js is vendored rather than loaded from a CDN, so the application works
offline and no request leaves the machine for a script.

### Simple Icons provider marks

`crates/xeloxy-ui/src/assets/modules/provider-marks.js` vendors the selected
SVG path bodies for 33 provider marks from Simple Icons icon set 16.34.0. The
source was the locally available `@iconify-json/simple-icons` package 1.2.99,
whose package metadata and `info.json` both declare the icon set as CC0-1.0.

The generated module contains only the selected path data. It does not add an
npm dependency to XELOXY, and the application never loads a provider logo from
the network. Unknown remote providers use a deterministic local monogram;
unknown providers that run on the machine use XELOXY's original local-runtime
mark.

### The avatar likeness

`crates/xeloxy-ui/src/assets/avatar/portrait.jpg` is the likeness source for
the nano-cube face. It is the person's own image, kept in the repository, and
is not redistributed outside it.

## External programs

The OpenCode V2 engine in the table is bundled in the customer setup as a
verified third-party binary. The other programs listed there are called or
detected on the machine, but XELOXY does not bundle them and the setup never
installs them. Each keeps its own licence, and the person is responsible for
the copy on their machine.

| Program | Role | Licence |
|---|---|---|
| OpenCode V2 engine (`opencode2.exe`) | the headless engine the supervisor starts | distributed under its own licence by its publisher. The installed sidecar on this machine carries no licence file beside the binary, so the terms are the ones that came with that install. |
| WebView2 Runtime | the browser engine the desktop window uses | proprietary, from Microsoft. The Evergreen runtime is installed per machine and is not redistributed. |
| Node.js | optional, for the JavaScript tooling around the workspace | MIT |
| Git | optional, for the workspace's git service | GPL-2.0 |
| Python 3.12 | optional, for the extension runtime | PSF License |
| uv | optional, manages the Python runtime | MIT OR Apache-2.0 |
| Docker, through Kiri | optional, the external container runtime | Apache-2.0 |

## Reference installations

Two installations on this machine were read as references. Neither is
redistributed with XELOXY, and no code from either has been copied into the
repository.

| Project | Licence | What was read |
|---|---|---|
| Hermes Agent, Nous Research | MIT, `Copyright (c) 2025 Nous Research` | the source tree under `.research_cache/hermes-agent`, for the tool-store pattern and the state decomposition |
| OpenWork, Different AI, Inc. | MIT outside `/ee`; the `/ee` directory is under the OpenWork Enterprise Edition License | the source tree under `.research_cache/openwork`, for the MCP App model, the codemode package and the installer packages |

The OpenWork Enterprise Edition License requires a subscription for production
use of the content under `/ee`, with two exceptions: production use by an
organisation of up to five users excluding the Enterprise Features, and
internal evaluation for up to thirty days from first deployment. Nothing from
`/ee` has been used in XELOXY.

`docs/REFERENCE_ANALYSIS.md` records the adoption decisions in full.

## The research cache

`.research_cache/` holds the two reference source trees and the live OpenCode
OpenAPI document. It is a working cache for the analysis, not a vendored
dependency, and it is excluded from the repository.
