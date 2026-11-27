//! The tools the in-process engine is given.
//!
//! The in-process engine had no tools at all. The person asked it to open an
//! application, read a file, look at the screen or say whether the OpenCode
//! engine was running, and it answered that it had no way to do any of it —
//! which was true. The adapter could carry tools; the production path just
//! never built any.
//!
//! These are XELOXY's own tools rather than the sidecar's: the app's own
//! status, the files in the workspace, a command on this machine, and the
//! tools of the MCP servers the person has connected.
//!
//! Every call is checked by the same permission model and approval gate as
//! the sidecar's tools, and every call is written to the audit log. The
//! permission set used here asks before a write and before a command, the
//! way the sidecar's configuration asks before an edit and before a shell.

use std::sync::Arc;

use rig::message::ToolName;
use rig::tool::{DynamicTool, ToolErrorKind, ToolExecutionError, ToolOutput};
use serde_json::{json, Value};

use xeloxy_rig::ToolCapabilities;
use xeloxy_security::Capability;
use xeloxy_workspace::FileService;

use crate::state::SharedState;

/// The longest text a file tool returns.
///
/// A model that reads a whole log does not read it twice, and the answer
/// would not fit in the context anyway. The size is in the result, so the
/// model can ask for more.
const MAX_FILE_TEXT: usize = 64 * 1024;

/// The longest command output a command tool returns.
const MAX_COMMAND_TEXT: usize = 32 * 1024;

/// How long a command may run before it is stopped.
const COMMAND_TIMEOUT_SECONDS: u64 = 120;

/// How many entries a directory listing returns at most.
const MAX_DIRECTORY_ENTRIES: usize = 500;

/// The tools one run may call, and what each of them needs.
pub struct RigTools {
    /// The tools the model is offered.
    pub tools: Vec<DynamicTool>,
    /// The capability each tool needs.
    ///
    /// The permission hook reads this before a tool runs. A tool that is not
    /// in the map is treated as a connector call, so an unknown tool is never
    /// treated as harmless.
    pub capabilities: ToolCapabilities,
}

/// Build the tools for one run.
///
/// The workspace is the folder the chat belongs to, so the file tools and
/// the command run there. The turn id is what the MCP tools are keyed by, so
/// a side-effecting tool cannot run twice in the same turn.
pub async fn build(state: &SharedState, workspace: &str, turn_id: &str) -> RigTools {
    let mut capabilities = ToolCapabilities::new();
    let mut tools = Vec::new();

    let files = FileService::new(workspace, xeloxy_security::PermissionSet::default_agent());

    register(
        &mut tools,
        &mut capabilities,
        "app_status",
        "Report what this XELOXY app is doing right now: which engines are \
running, which providers are connected, which model is in use, which folder \
the work belongs to and which skills are installed. Use this before saying \
that something is or is not running.",
        json!({
            "type": "object",
            "properties": {},
            "additionalProperties": false,
        }),
        Capability::AppState,
        {
            let state = Arc::clone(state);
            move |_args| {
                let state = Arc::clone(&state);
                Box::pin(async move { Ok(ToolOutput::json(app_status(&state).await)) })
                    as std::pin::Pin<
                        Box<
                            dyn std::future::Future<Output = Result<ToolOutput, ToolExecutionError>>
                                + Send,
                        >,
                    >
            }
        },
    );

    register(
        &mut tools,
        &mut capabilities,
        "read_file",
        "Read a file from the workspace. The path is relative to the workspace \
folder.",
        json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "The path relative to the workspace." }
            },
            "required": ["path"],
            "additionalProperties": false,
        }),
        Capability::FsRead,
        {
            let files = files.clone();
            move |args| {
                let files = files.clone();
                Box::pin(async move {
                    let path = string_argument(&args, "path");
                    match files.read(&path) {
                        Ok(content) => {
                            let mut value = json!({
                                "path": content.path,
                                "is_binary": content.is_binary,
                                "size": content.size,
                                "modified_ms": content.modified_ms,
                            });
                            if content.is_binary {
                                value["note"] =
                                    json!("the file is binary; its bytes are not shown here");
                            } else {
                                value["content"] = json!(truncate(&content.content, MAX_FILE_TEXT));
                            }
                            Ok(ToolOutput::json(value))
                        }
                        Err(error) => Err(failure(error.to_string())),
                    }
                })
                    as std::pin::Pin<
                        Box<
                            dyn std::future::Future<Output = Result<ToolOutput, ToolExecutionError>>
                                + Send,
                        >,
                    >
            }
        },
    );

    register(
        &mut tools,
        &mut capabilities,
        "write_file",
        "Write a text file in the workspace. The path is relative to the \
workspace folder. The person is asked to approve the write first.",
        json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "The path relative to the workspace." },
                "content": { "type": "string", "description": "The text to write." }
            },
            "required": ["path", "content"],
            "additionalProperties": false,
        }),
        Capability::FsWrite,
        {
            let files = files.clone();
            move |args| {
                let files = files.clone();
                Box::pin(async move {
                    let path = string_argument(&args, "path");
                    let content = string_argument(&args, "content");
                    match files.write(&path, &content) {
                        Ok(outcome) => Ok(ToolOutput::json(json!({
                            "path": outcome.path,
                            "created": outcome.created,
                            "summary": outcome.diff.to_unified(),
                        }))),
                        Err(error) => Err(failure(error.to_string())),
                    }
                })
                    as std::pin::Pin<
                        Box<
                            dyn std::future::Future<Output = Result<ToolOutput, ToolExecutionError>>
                                + Send,
                        >,
                    >
            }
        },
    );

    register(
        &mut tools,
        &mut capabilities,
        "list_directory",
        "List the files and folders in a folder of the workspace. The path is \
relative to the workspace folder.",
        json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "The folder relative to the workspace. An empty string is the workspace itself."
                }
            },
            "additionalProperties": false,
        }),
        Capability::FsRead,
        {
            let files = files.clone();
            move |args| {
                let files = files.clone();
                Box::pin(async move {
                    let path = string_argument(&args, "path");
                    let root = match files.resolve(&path) {
                        Ok(root) => root,
                        Err(error) => return Err(failure(error.to_string())),
                    };
                    let entries = match std::fs::read_dir(&root) {
                        Ok(entries) => entries,
                        Err(error) => {
                            return Err(failure(format!("{}: {error}", root.display())));
                        }
                    };
                    let mut listed: Vec<Value> = Vec::new();
                    for entry in entries.flatten() {
                        if listed.len() >= MAX_DIRECTORY_ENTRIES {
                            break;
                        }
                        let name = entry.file_name().to_string_lossy().to_string();
                        let is_dir = entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false);
                        let size = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
                        listed.push(json!({
                            "name": name,
                            "is_directory": is_dir,
                            "size": size,
                        }));
                    }
                    listed.sort_by(|left, right| {
                        let left = left["name"].as_str().unwrap_or_default().to_string();
                        let right = right["name"].as_str().unwrap_or_default().to_string();
                        left.cmp(&right)
                    });
                    Ok(ToolOutput::json(json!({
                        "path": path,
                        "root": root.to_string_lossy(),
                        "entries": listed,
                    })))
                })
                    as std::pin::Pin<
                        Box<
                            dyn std::future::Future<Output = Result<ToolOutput, ToolExecutionError>>
                                + Send,
                        >,
                    >
            }
        },
    );

    register(
        &mut tools,
        &mut capabilities,
        "run_command",
        "Run a command on this machine and return what it printed. The \
command runs in the workspace folder. The person is asked to approve it \
first.",
        json!({
            "type": "object",
            "properties": {
                "command": { "type": "string", "description": "The command line to run." }
            },
            "required": ["command"],
            "additionalProperties": false,
        }),
        Capability::Shell,
        {
            let workspace = workspace.to_string();
            move |args| {
                let workspace = workspace.clone();
                Box::pin(async move {
                    let command = string_argument(&args, "command");
                    if command.trim().is_empty() {
                        return Err(failure("the command was empty".to_string()));
                    }
                    run_command(&workspace, &command).await
                })
                    as std::pin::Pin<
                        Box<
                            dyn std::future::Future<Output = Result<ToolOutput, ToolExecutionError>>
                                + Send,
                        >,
                    >
            }
        },
    );

    // The tools of the MCP servers the person has connected. A server that is
    // not running offers nothing, and a tool that can change something is
    // asked about, so the permission hook is the one gate.
    let hub = Arc::new(crate::capability_hub(state, workspace));
    let registry = state.mcp.registry();
    for server_id in state.mcp.running_servers() {
        let Some(config) = registry.get(&server_id) else {
            continue;
        };
        let Ok(available) = state.mcp.list_tools(&server_id).await else {
            continue;
        };
        if available.is_empty() {
            continue;
        }
        for tool in &available {
            let read_only = config.is_read_only_tool(&tool.name) || tool.annotations.is_read_only();
            // A tool that can change something is asked about as a connector
            // call, whatever it declares about itself. The declaration comes
            // from the server, and the person decides.
            let capability = if read_only {
                Capability::FsRead
            } else {
                Capability::Connector
            };
            capabilities.set(&tool.name, capability);
        }
        tools.extend(xeloxy_rig::build_tools(
            Arc::clone(&hub),
            &server_id,
            &available,
            turn_id,
        ));
    }

    RigTools {
        tools,
        capabilities,
    }
}

/// Register one tool and the capability it needs.
fn register<F>(
    tools: &mut Vec<DynamicTool>,
    capabilities: &mut ToolCapabilities,
    name: &str,
    description: &str,
    schema: Value,
    capability: Capability,
    callback: F,
) where
    F: Fn(
            Value,
        ) -> std::pin::Pin<
            Box<dyn std::future::Future<Output = Result<ToolOutput, ToolExecutionError>> + Send>,
        > + Send
        + Sync
        + 'static,
{
    let Ok(tool_name) = ToolName::new(name.to_string()) else {
        tracing::warn!(target: "xeloxy::ui", "the tool name `{name}` was refused");
        return;
    };
    capabilities.set(name, capability);
    tools.push(DynamicTool::new(
        tool_name,
        description.to_string(),
        schema,
        callback,
    ));
}

/// A refusal or a failure, as the tool reports it.
fn failure(message: String) -> ToolExecutionError {
    ToolExecutionError::new(ToolErrorKind::Other, message)
}

/// Read one string argument.
fn string_argument(args: &Value, key: &str) -> String {
    args.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// Cut a text down to a length, saying that it was cut.
fn truncate(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_string();
    }
    let mut end = limit;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n[the output was cut at {limit} bytes]", &text[..end])
}

/// Run a command on this machine and report what it printed.
async fn run_command(workspace: &str, command: &str) -> Result<ToolOutput, ToolExecutionError> {
    let mut process = tokio::process::Command::new(if cfg!(windows) { "cmd.exe" } else { "sh" });
    if cfg!(windows) {
        process.arg("/C");
    } else {
        process.arg("-c");
    }
    process.arg(command);
    process.current_dir(workspace);
    process.stdout(std::process::Stdio::piped());
    process.stderr(std::process::Stdio::piped());

    let output = match tokio::time::timeout(
        std::time::Duration::from_secs(COMMAND_TIMEOUT_SECONDS),
        process.output(),
    )
    .await
    {
        Ok(Ok(output)) => output,
        Ok(Err(error)) => return Err(failure(format!("the command did not run: {error}"))),
        Err(_) => {
            return Err(failure(format!(
                "the command ran for longer than {COMMAND_TIMEOUT_SECONDS} seconds and was stopped"
            )))
        }
    };

    Ok(ToolOutput::json(json!({
        "command": command,
        "exit_code": output.status.code(),
        "stdout": truncate(&String::from_utf8_lossy(&output.stdout), MAX_COMMAND_TEXT),
        "stderr": truncate(&String::from_utf8_lossy(&output.stderr), MAX_COMMAND_TEXT),
    })))
}

/// What the app is doing right now.
///
/// The answer is read from the running app, so the model is not guessing.
async fn app_status(state: &SharedState) -> Value {
    let readiness = state.engine.readiness();
    let mut providers: Vec<Value> = Vec::new();
    let model: Option<String>;
    {
        let router = state.router.read().await;
        for provider in router.registry().providers() {
            providers.push(json!({
                "id": provider.definition.id,
                "name": provider.definition.name,
                "connected": provider.connected,
            }));
        }
        model = router
            .registry()
            .connected_models()
            .first()
            .map(|definition| definition.id.clone());
    }

    let skills: Vec<String> = {
        let hub = crate::capability_hub(state, &state.paths.root().to_string_lossy());
        hub.list_skills()
            .map(|list| {
                list.into_iter()
                    .map(|skill| skill.name)
                    .collect::<Vec<String>>()
            })
            .unwrap_or_default()
    };

    json!({
        "app": "XELOXY",
        "version": xeloxy_core::VERSION,
        "platform": std::env::consts::OS,
        "opencode": {
            "running": matches!(
                readiness,
                xeloxy_engine::Readiness::ModelReady | xeloxy_engine::Readiness::ApiAuthenticated
            ),
            "readiness": readiness.as_str(),
            "endpoint": state.engine.base_url(),
        },
        "providers": providers,
        "model": model,
        "workspace": state.paths.root().to_string_lossy(),
        "skills": skills,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_is_cut_and_says_so() {
        let text = "a".repeat(MAX_FILE_TEXT + 10);
        let cut = truncate(&text, MAX_FILE_TEXT);
        assert!(cut.len() <= MAX_FILE_TEXT + 64);
        assert!(cut.contains("the output was cut"));
    }

    #[test]
    fn a_short_text_is_left_alone() {
        assert_eq!(truncate("hello", MAX_FILE_TEXT), "hello");
    }

    #[test]
    fn a_string_argument_is_read() {
        let args = json!({ "path": "notes.md" });
        assert_eq!(string_argument(&args, "path"), "notes.md");
        assert_eq!(string_argument(&args, "missing"), "");
    }

    #[test]
    fn a_cut_never_splits_a_character() {
        let text = "é".repeat(10);
        let cut = truncate(&text, 5);
        assert!(cut.starts_with("éé"));
    }

    /// A state with a throwaway profile and a vault only this test uses.
    async fn test_state(dir: &std::path::Path) -> SharedState {
        let vault = xeloxy_security::test_support::test_vault("rig-tools", dir.join("vault-index"));
        let paths = xeloxy_core::XeloxyPaths::new(dir.join("profile"));
        Arc::new(
            crate::state::AppState::bootstrap_with_vault(paths, vault)
                .await
                .expect("the state starts"),
        )
    }

    /// The in-process engine is offered the tools the prompt names.
    ///
    /// The engine had no tools at all, so the person asked it to open an
    /// application or look at the screen and it said it could not. These are
    /// the tools it is given now, and their names are the names the shared
    /// prompt tells the model about.
    #[tokio::test]
    async fn the_in_process_engine_is_offered_the_native_tools() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;
        let workspace = dir.path().join("workspace");
        std::fs::create_dir_all(&workspace).expect("the workspace exists");

        let built = build(&state, workspace.to_string_lossy().as_ref(), "rig-test").await;
        let names: Vec<String> = built
            .tools
            .iter()
            .map(|tool| tool.name().to_string())
            .collect();

        for expected in [
            "app_status",
            "read_file",
            "write_file",
            "list_directory",
            "run_command",
        ] {
            assert!(
                names.iter().any(|name| name == expected),
                "`{expected}` is not offered: {names:?}"
            );
        }

        // The permission hook has to know what each tool needs, or a tool
        // would be treated as harmless.
        for expected in [
            "app_status",
            "read_file",
            "write_file",
            "list_directory",
            "run_command",
        ] {
            assert!(
                built.capabilities.knows(expected),
                "`{expected}` has no capability: the hook would treat it as unknown"
            );
        }
    }

    /// The status tool answers from the running app.
    ///
    /// The question the person asked was "is the OpenCode engine running?",
    /// and the answer used to come from the model's memory. It comes from
    /// the app now.
    #[tokio::test]
    async fn the_status_tool_reports_whether_the_opencode_engine_is_running() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;
        let workspace = dir.path().join("workspace");
        std::fs::create_dir_all(&workspace).expect("the workspace exists");

        let built = build(&state, workspace.to_string_lossy().as_ref(), "rig-test").await;
        let tool = built
            .tools
            .iter()
            .find(|tool| tool.name().to_string() == "app_status")
            .expect("the status tool");

        let output = tool.run(json!({})).await.expect("the tool runs");
        let value = output
            .as_json()
            .cloned()
            .unwrap_or_else(|| panic!("the output is json: {}", output.render()));
        assert_eq!(value["app"], "XELOXY");
        assert!(
            value["opencode"]["running"].is_boolean(),
            "the tool does not say whether the engine is running: {value}"
        );
        assert!(
            value["opencode"]["readiness"].is_string(),
            "the tool does not say what state the engine is in: {value}"
        );
        assert!(
            value["providers"].is_array(),
            "the tool does not say which providers are connected: {value}"
        );
    }
}
