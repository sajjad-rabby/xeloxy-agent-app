# The sidecar isolation: what the hang was, and what fixed it

Date: 2026-11-13
Branch: `wip/phase0-2026-11-07`

## The symptom

The OpenCode sidecar XELOXY starts answered the readiness ladder with
`model_ready`, but the v2 prompt route failed on every attempt:

```
POST /api/session/{id}/prompt  ->  500 UnknownError
```

The interface showed it plainly, in the engine details panel:

> v2 prompt endpoint failed on the pinned OpenCode build (engine error: POST …)

The legacy route was used as a fallback, and it hung instead of answering, so a
message could take minutes. The app reported the fallback honestly, but the
fallback was a workaround for a fault that was not in XELOXY's code.

## The cause

XELOXY's sidecar and another desktop agent application's sidecar were **sharing
one OpenCode data directory and one global configuration**.

The OpenCode data directory on Windows is the XDG default:

```
C:\Users\Sajjad\.local\share\opencode\
    opencode.db                       4,533,215,232 bytes  (4.53 GB)
    opencode.db-wal                      35,000,000 bytes
    opencode.db.pre-v2clean-20260926.bak  1.1 GB
    log\opencode.log                    75 MB
    snapshot\…
```

The shared log carries both applications. XELOXY's run loads the global
configuration and then its own:

```
run=47fa19ab  loading path=C:\Users\Sajjad\.config\opencode\opencode.json
run=47fa19ab  loading path=E:\XELOXY-Rust\profile-wpc\config\engine\opencode.json
run=9fc4d02b  agent=<the other application's id>  …  (that application's own sidecar, same file)
```

The v2 prompt path failed inside that shared database:

```
SQLiteError: no such table: session_input
    at V2Session.prompt (chunk-39qy00xd.js)
```

The table was missing from a 4.53 GB database that two applications were
writing to at once, one of them a different application with its own schema
history.

Two pieces of evidence put the fault outside XELOXY:

1. Another installed agent application's own engine panel showed the same v2
   prompt 500 (`docs/issues/1.png`). That application was failing the same way,
   on the same sidecar build, at the same time.
2. The failure was in the sidecar's own database layer, in a table XELOXY never
   touches.

The shared global configuration was a second problem: XELOXY's sidecar loaded
`C:\Users\Sajjad\.config\opencode\opencode.json`, so another application's MCP
servers and skills were offered inside XELOXY, with duplicate-skill warnings in
the log.

## The fix

The supervisor now gives the sidecar its own data and configuration, inside the
XELOXY profile:

| What | Where it comes from | Where it goes |
|---|---|---|
| `XDG_DATA_HOME` | `EngineConfig.data_dir` | `<profile>/config/engine/data` |
| `XDG_CONFIG_HOME` | `EngineConfig.config_home` | `<profile>/config/engine/config` |
| The provider keys | the credential vault | the child process's environment, as `XELOXY_PROVIDER_<ID>` |

The files:

- `crates/xeloxy-engine/src/config.rs` — `EngineConfig.data_dir`,
  `EngineConfig.config_home`, `EngineConfig.provider_env`.
- `crates/xeloxy-engine/src/supervisor.rs` — the child is started with
  `XDG_DATA_HOME`, `XDG_CONFIG_HOME` and the provider variables;
  `set_provider_env` replaces the variables before the next start.
- `crates/xeloxy-ui/src/engine_config.rs` — the sidecar's configuration is
  written with the connected providers in it, and the key is named by its
  variable (`{env:XELOXY_PROVIDER_NVIDIA_NIM}`) and never written down.
- `crates/xeloxy-ui/src/state.rs` — the profile's own directories are handed to
  the supervisor at start.
- `crates/xeloxy-ui/src/lib.rs` — connecting a provider rewrites the
  configuration, hands the key over in the environment and starts the sidecar
  again, so a provider connected at runtime reaches the sidecar too.

Five tests cover the provider block: a connected provider is named, an
unconnected one is not, the key is named by its variable and never written, the
key is handed over in the environment, and a provider without a key is not
handed over.

## The verification, live, on the release build

| Check | Result |
|---|---|
| The sidecar's own database | `E:\XELOXY-Rust\profile-wpc\config\engine\data\opencode\opencode.db`, 249,856 bytes, with its own `-shm`, `-wal` and `log\opencode.log` |
| The shared database | untouched by XELOXY: `C:\Users\Sajjad\.local\share\opencode\opencode.db` is no longer written by this app |
| The engine state | `model_ready`, `provider_connected=true`, `server_version=1.18.30`, `active_model=nvidia/nemotron-3.5-lightning-30b-a3b` |
| The prompt transport | `v2`, with the reason "v2 contract selected by default" — the fallback is no longer used |
| The v2 prompt route | `POST /api/session/{id}/prompt` with `{"prompt":{"text":"Reply with the single word: ready"}}` → **HTTP 200 in 10 ms**, message `msg_1d1bfa52e0015cM7FlRlTI6G6u` |
| The answer | the session's own default model answered 3 s later; that model is the sidecar's deprecated `crouton-alpha-free`, so the answer carried a provider-level HTTP 410. The route was healthy; XELOXY's own chat path names the NVIDIA model, and the smoke test got a real reply |
| The permission flow | the sidecar asks (`effect:"ask"`) → "always" is saved (`psv_1d1bec518002gkebcbc5KMtB2p`) → XELOXY withdraws it (`{"count":1,"state":"cleared"}`) → the saved list is empty → the sidecar asks again |
| The UI smoke suite | **78/78 checks passed** against the release build with the isolated sidecar |

## What is still shared, and what is not done

- `C:\Users\Sajjad\.agents\skills` still loads into the sidecar. OpenCode reads
  that path directly and it is not XDG-scoped, so it cannot be redirected with
  the two variables above. It is a known gap, not a hidden one.
- `XDG_CACHE_HOME` and `XDG_STATE_HOME` are not isolated. The ask was the data
  and the configuration, and those are the two that carried the fault.
- The 4.53 GB shared database is still on the machine. It belongs to that other
  application, and the C: cleanup list in `docs/C_CLEANUP.md` waits for the WP-H
  reinstall smoke tests.
