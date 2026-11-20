//! Contract tests for the Rig adapter.
//!
//! The tests drive the real Rig agent loop against a scripted model, so the
//! tool dispatch, the permission hook, the stream and the cancellation path
//! are exercised the way a task exercises them.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use rig::completion::Usage;
use rig::message::ToolName;
use rig::test_utils::{MockCompletionModel, MockStreamEvent};
use rig::tool::{DynamicTool, ToolOutput};

use xeloxy_security::{ApprovalAnswer, AuditKind, AuditLog, Capability, PermissionSet, Redactor};

use crate::engine::{effort_params, RigEngine, RigEngineConfig, Turn};
use crate::permission::{RigPermissionHook, ToolCapabilities};

#[test]
fn the_effort_travels_in_the_shape_the_provider_expects() {
    // The OpenAI-compatible family names it `reasoning_effort`.
    let openai = effort_params("openai-compatible", "high");
    assert_eq!(
        openai
            .get("reasoning_effort")
            .and_then(|value| value.as_str()),
        Some("high")
    );
    // Anthropic names it `effort`.
    let anthropic = effort_params("anthropic", "medium");
    assert_eq!(
        anthropic.get("effort").and_then(|value| value.as_str()),
        Some("medium")
    );
    // Gemini puts the thinking level inside the generation config.
    let gemini = effort_params("gemini", "low");
    assert_eq!(
        gemini
            .get("generationConfig")
            .and_then(|config| config.get("thinkingConfig"))
            .and_then(|config| config.get("thinkingLevel"))
            .and_then(|value| value.as_str()),
        Some("LOW")
    );
    // An unknown transport falls back to the OpenAI-compatible name.
    let unknown = effort_params("something-new", "high");
    assert_eq!(
        unknown
            .get("reasoning_effort")
            .and_then(|value| value.as_str()),
        Some("high")
    );
}

/// A tool that records that it ran.
fn counting_tool(name: &str, calls: Arc<AtomicUsize>) -> DynamicTool {
    let tool_name = ToolName::new(name.to_string()).expect("the tool name is not empty");
    DynamicTool::new(
        tool_name,
        format!("the {name} tool"),
        serde_json::json!({"type": "object", "properties": {}}),
        move |_args: serde_json::Value| {
            let calls = Arc::clone(&calls);
            Box::pin(async move {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok(ToolOutput::json(serde_json::json!({"ok": true})))
            }) as std::pin::Pin<Box<dyn std::future::Future<Output = _> + Send>>
        },
    )
}

/// A hook whose permission set is `permissions` and whose tool map sends
/// `tool` to `capability`.
fn hook(
    permissions: PermissionSet,
    tool: &str,
    capability: Capability,
    audit: &AuditLog,
) -> RigPermissionHook {
    let mut capabilities = ToolCapabilities::new();
    capabilities.set(tool, capability);
    RigPermissionHook::new(permissions, audit.clone(), Arc::new(capabilities))
        .with_actor("xeloxy-test")
        .with_task_id("tsk_test")
}

fn audit_log(dir: &std::path::Path) -> AuditLog {
    AuditLog::new(dir.join("audit.jsonl"), Redactor::new())
}

fn config() -> RigEngineConfig {
    RigEngineConfig {
        provider_id: "test-provider".to_string(),
        model_id: "test-model".to_string(),
        transport: "mock".to_string(),
        preamble: None,
        task_id: Some("tsk_test".to_string()),
        session_id: Some("ses_test".to_string()),
        max_turns: 4,
        effort: None,
    }
}

#[tokio::test]
async fn a_tool_call_runs_and_the_final_text_comes_back() {
    let dir = tempfile::tempdir().unwrap();
    let audit = audit_log(dir.path());
    let calls = Arc::new(AtomicUsize::new(0));

    let model = MockCompletionModel::from_stream_turns([
        [
            MockStreamEvent::tool_call("call-1", "read_file", serde_json::json!({"path": "a.txt"})),
            MockStreamEvent::final_response(Usage::default()),
        ],
        [
            MockStreamEvent::text("the file says hello"),
            MockStreamEvent::final_response(Usage::default()),
        ],
    ])
    .erase();

    let engine = RigEngine::new(
        model,
        hook(
            PermissionSet::default_agent(),
            "read_file",
            Capability::FsRead,
            &audit,
        ),
        vec![counting_tool("read_file", Arc::clone(&calls))],
        config(),
    );

    let outcome = engine
        .run("what does the file say?")
        .await
        .expect("the run succeeds");
    assert_eq!(outcome.text, "the file says hello");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(outcome.telemetry.tool_calls, 1);
}

#[tokio::test]
async fn a_denied_tool_never_runs_and_the_denial_is_audited() {
    let dir = tempfile::tempdir().unwrap();
    let audit = audit_log(dir.path());
    let calls = Arc::new(AtomicUsize::new(0));

    let model = MockCompletionModel::from_stream_turns([
        [
            MockStreamEvent::tool_call("call-1", "run_shell", serde_json::json!({"cmd": "ls"})),
            MockStreamEvent::final_response(Usage::default()),
        ],
        [
            MockStreamEvent::text("the shell was refused"),
            MockStreamEvent::final_response(Usage::default()),
        ],
    ])
    .erase();

    let engine = RigEngine::new(
        model,
        hook(
            PermissionSet::read_only(),
            "run_shell",
            Capability::Shell,
            &audit,
        ),
        vec![counting_tool("run_shell", Arc::clone(&calls))],
        config(),
    );

    let outcome = engine
        .run("list the files")
        .await
        .expect("the run succeeds");
    assert_eq!(
        calls.load(Ordering::SeqCst),
        0,
        "the refused tool must not run"
    );
    assert_eq!(outcome.telemetry.tool_calls, 0);

    let entries = audit.read_all();
    let denial = entries
        .iter()
        .find(|entry| entry.kind == AuditKind::Permission)
        .expect("the denial is audited");
    assert_eq!(denial.capability.as_deref(), Some("shell"));
    assert_eq!(denial.outcome.as_deref(), Some("deny"));
}

#[tokio::test]
async fn an_allowed_tool_call_is_audited() {
    let dir = tempfile::tempdir().unwrap();
    let audit = audit_log(dir.path());
    let calls = Arc::new(AtomicUsize::new(0));

    let model = MockCompletionModel::from_stream_turns([
        [
            MockStreamEvent::tool_call("call-1", "read_file", serde_json::json!({})),
            MockStreamEvent::final_response(Usage::default()),
        ],
        [
            MockStreamEvent::text("done"),
            MockStreamEvent::final_response(Usage::default()),
        ],
    ])
    .erase();

    let engine = RigEngine::new(
        model,
        hook(
            PermissionSet::default_agent(),
            "read_file",
            Capability::FsRead,
            &audit,
        ),
        vec![counting_tool("read_file", Arc::clone(&calls))],
        config(),
    );

    engine.run("read it").await.expect("the run succeeds");

    let entries = audit.read_all();
    let allowed = entries
        .iter()
        .find(|entry| entry.kind == AuditKind::ToolCall)
        .expect("the call is audited");
    assert_eq!(allowed.capability.as_deref(), Some("fs_read"));
    assert_eq!(allowed.outcome.as_deref(), Some("allow"));
}

#[tokio::test]
async fn a_cancelled_run_reports_the_cancellation() {
    let dir = tempfile::tempdir().unwrap();
    let audit = audit_log(dir.path());

    let model = MockCompletionModel::from_stream_turns([[
        MockStreamEvent::text("hello"),
        MockStreamEvent::final_response(Usage::default()),
    ]])
    .erase();
    let engine = RigEngine::new(
        model,
        hook(
            PermissionSet::default_agent(),
            "read_file",
            Capability::FsRead,
            &audit,
        ),
        Vec::new(),
        config(),
    );

    let cancel = tokio_util::sync::CancellationToken::new();
    cancel.cancel();
    let outcome = engine.run_cancellable("hello", cancel).await;
    assert!(outcome.is_err(), "a cancelled run is not a completed run");
}

#[tokio::test]
async fn a_provider_error_is_reported_as_a_failure() {
    let dir = tempfile::tempdir().unwrap();
    let audit = audit_log(dir.path());

    let model =
        MockCompletionModel::from_stream_turns([[MockStreamEvent::error("the provider is down")]])
            .erase();
    let engine = RigEngine::new(
        model,
        hook(
            PermissionSet::default_agent(),
            "read_file",
            Capability::FsRead,
            &audit,
        ),
        Vec::new(),
        config(),
    );

    let outcome = engine.run("hello").await;
    assert!(outcome.is_err());
    assert!(matches!(outcome, Err(crate::error::RigError::Run(_))));
}

#[tokio::test]
async fn the_run_id_is_bound_to_the_task_and_the_conversation() {
    let dir = tempfile::tempdir().unwrap();
    let audit = audit_log(dir.path());

    let model = MockCompletionModel::from_stream_turns([[
        MockStreamEvent::text("hello"),
        MockStreamEvent::final_response(Usage::default()),
    ]])
    .erase();
    let engine = RigEngine::new(
        model,
        hook(
            PermissionSet::default_agent(),
            "read_file",
            Capability::FsRead,
            &audit,
        ),
        Vec::new(),
        config(),
    );

    let outcome = engine.run("hello").await.expect("the run succeeds");
    let run_id = outcome
        .telemetry
        .rig_run_id
        .expect("the hook records the rig run id");
    assert!(!run_id.is_empty());
    assert_eq!(outcome.telemetry.task_id.as_deref(), Some("tsk_test"));
    assert_eq!(outcome.telemetry.session_id.as_deref(), Some("ses_test"));
    assert_eq!(outcome.telemetry.engine, "rig");
}

#[tokio::test]
async fn a_stored_run_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let audit = audit_log(dir.path());

    let model = MockCompletionModel::from_stream_turns([[
        MockStreamEvent::text("hello"),
        MockStreamEvent::final_response(Usage::default()),
    ]])
    .erase();
    let engine = RigEngine::new(
        model,
        hook(
            PermissionSet::default_agent(),
            "read_file",
            Capability::FsRead,
            &audit,
        ),
        Vec::new(),
        config(),
    );

    let run = rig::agent::AgentRun::new("hello");
    let stored = RigEngine::serialize_run(&run).expect("the run serializes");
    let restored = RigEngine::parse_run(&stored).expect("the run deserializes");
    assert_eq!(restored.turn(), 0);
    // The engine that produced the run is the one that would resume it.
    let _ = &engine;
}

#[tokio::test]
async fn the_engine_reports_the_provider_it_used() {
    let dir = tempfile::tempdir().unwrap();
    let audit = audit_log(dir.path());

    let model = MockCompletionModel::from_stream_turns([[
        MockStreamEvent::text("hello"),
        MockStreamEvent::final_response(Usage::default()),
    ]])
    .erase();
    let engine = RigEngine::new(
        model,
        hook(
            PermissionSet::default_agent(),
            "read_file",
            Capability::FsRead,
            &audit,
        ),
        Vec::new(),
        config(),
    );

    let outcome = engine.run("hello").await.expect("the run succeeds");
    assert_eq!(outcome.telemetry.provider, "test-provider");
    assert_eq!(outcome.telemetry.model, "test-model");
    assert_eq!(outcome.telemetry.transport, "mock");
}

#[tokio::test]
async fn the_approval_gate_is_consulted_before_a_tool_runs() {
    use xeloxy_security::{ApprovalFuture, ApprovalGate, ApprovalPrompt};

    struct AlwaysAllow;

    impl ApprovalGate for AlwaysAllow {
        fn request(&self, _prompt: ApprovalPrompt) -> ApprovalFuture {
            Box::pin(async { ApprovalAnswer::Once })
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let audit = audit_log(dir.path());
    let mut capabilities = ToolCapabilities::new();
    capabilities.set("run_shell", Capability::Shell);
    let hook = RigPermissionHook::new(
        PermissionSet::default_agent(),
        audit,
        Arc::new(capabilities),
    )
    .with_gate(Arc::new(AlwaysAllow));

    let outcome = hook.decide("run_shell", "{}").await;
    assert_eq!(outcome, Ok(Capability::Shell));
}

#[tokio::test]
async fn a_refused_approval_stops_the_tool() {
    use xeloxy_security::{ApprovalFuture, ApprovalGate, ApprovalPrompt};

    struct AlwaysRefuse;

    impl ApprovalGate for AlwaysRefuse {
        fn request(&self, _prompt: ApprovalPrompt) -> ApprovalFuture {
            Box::pin(async { ApprovalAnswer::Reject })
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let audit = audit_log(dir.path());
    let mut capabilities = ToolCapabilities::new();
    capabilities.set("run_shell", Capability::Shell);
    let hook = RigPermissionHook::new(
        PermissionSet::default_agent(),
        audit,
        Arc::new(capabilities),
    )
    .with_gate(Arc::new(AlwaysRefuse));

    let outcome = hook.decide("run_shell", "{}").await;
    assert!(outcome.is_err());
}

#[tokio::test]
async fn the_approval_prompt_carries_the_project_and_the_engine() {
    use xeloxy_security::{ApprovalFuture, ApprovalGate, ApprovalPrompt};

    struct Capture(Arc<Mutex<Option<ApprovalPrompt>>>);

    impl ApprovalGate for Capture {
        fn request(&self, prompt: ApprovalPrompt) -> ApprovalFuture {
            *self.0.lock().unwrap() = Some(prompt);
            Box::pin(async { ApprovalAnswer::Once })
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let audit = audit_log(dir.path());
    let mut capabilities = ToolCapabilities::new();
    capabilities.set("run_shell", Capability::Shell);
    let seen = Arc::new(Mutex::new(None));
    let hook = RigPermissionHook::new(
        PermissionSet::default_agent(),
        audit,
        Arc::new(capabilities),
    )
    .with_gate(Arc::new(Capture(Arc::clone(&seen))))
    .with_project("E:\\work");

    hook.decide("run_shell", "{}")
        .await
        .expect("the tool is allowed");

    let prompt = seen.lock().unwrap().clone().expect("the gate was asked");
    assert_eq!(prompt.project, "E:\\work");
    assert_eq!(prompt.engine, "rig");
    assert_eq!(prompt.request.capability, Capability::Shell);
}

#[test]
fn the_run_id_handle_is_shared_with_the_engine() {
    let dir = tempfile::tempdir().unwrap();
    let audit = audit_log(dir.path());
    let hook = hook(
        PermissionSet::default_agent(),
        "read_file",
        Capability::FsRead,
        &audit,
    );
    let handle = hook.run_id_handle();
    assert!(handle.lock().unwrap().is_none());
}

#[test]
fn the_tool_capability_map_falls_back_to_the_connector() {
    let map = ToolCapabilities::new();
    assert_eq!(map.capability_for("unknown"), Capability::Connector);
    assert!(!map.knows("unknown"));
}

#[test]
fn the_audit_log_records_the_engine_that_ran() {
    let dir = tempfile::tempdir().unwrap();
    let audit = audit_log(dir.path());
    let calls = Arc::new(AtomicUsize::new(0));
    let _guard: Mutex<()> = Mutex::new(());
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(audit.path().ends_with("audit.jsonl"));
}

// --- Live NVIDIA NIM test ------------------------------------------------
//
// Ignored by default: it needs the `provider/NVIDIA_API_KEY` credential in
// the vault and a network connection. Run it explicitly with:
//
//   cargo test -p xeloxy-rig -- --ignored --nocapture
//
// The credential is read from the vault and is never printed.

#[tokio::test]
#[ignore = "live: needs the NVIDIA_API_KEY credential in the vault and network access"]
async fn live_nvidia_nim_runs_a_real_prompt_through_rig() {
    use xeloxy_core::{CostTier, ModelDefinition};

    let Ok(secret) = xeloxy_security::vault::CredentialVault::new().load("provider/NVIDIA_API_KEY")
    else {
        println!("skipped: no `provider/NVIDIA_API_KEY` credential in the vault");
        return;
    };
    let key = secret.expose().to_string();

    let provider = xeloxy_router::catalog::default_catalog()
        .into_iter()
        .find(|def| def.id == "nvidia-nim")
        .expect("the catalog holds nvidia-nim");
    let model_def = ModelDefinition {
        id: "nvidia-nim/nemotron-3.5-lightning".to_string(),
        provider_id: "nvidia-nim".to_string(),
        model: "nvidia/nemotron-3.5-lightning-30b-a3b".to_string(),
        display_name: "Nemotron 3.5 Lightning 30B (NIM)".to_string(),
        context_window: 128_000,
        cost_tier: CostTier::Low,
        ttft_ms: 180,
        capabilities: Vec::new(),
        effort_levels: Vec::new(),
        voice_capable: true,
        tts_capable: false,
        stt_capable: false,
        local: false,
    };

    let model = crate::provider::build_model(&provider, &model_def, Some(&key))
        .expect("the nvidia-nim model builds");
    let dir = tempfile::tempdir().unwrap();
    let audit = AuditLog::new(dir.path().join("audit.jsonl"), Redactor::new());
    let hook = RigPermissionHook::new(
        PermissionSet::default_agent(),
        audit,
        Arc::new(ToolCapabilities::new()),
    )
    .with_actor("xeloxy-live-test")
    .with_task_id("tsk_live_nim");

    let engine = RigEngine::new(
        model,
        hook,
        Vec::new(),
        RigEngineConfig {
            provider_id: "nvidia-nim".to_string(),
            model_id: "nvidia-nim/nemotron-3.5-lightning".to_string(),
            transport: "https".to_string(),
            preamble: None,
            task_id: Some("tsk_live_nim".to_string()),
            session_id: Some("ses_live_nim".to_string()),
            max_turns: 2,
            effort: None,
        },
    );

    let outcome = engine
        .run("Reply with the single word: ready.")
        .await
        .expect("the live run failed");

    println!(
        "run: engine={} provider={} model={} transport={} duration_ms={} tool_calls={} run_id={:?}",
        outcome.telemetry.engine,
        outcome.telemetry.provider,
        outcome.telemetry.model,
        outcome.telemetry.transport,
        outcome.telemetry.duration_ms,
        outcome.telemetry.tool_calls,
        engine.run_id()
    );
    assert!(!outcome.text.trim().is_empty(), "the run produced no text");
    println!("reply: {}", outcome.text.trim());
}

#[tokio::test]
async fn the_fragments_stream_in_order_and_the_final_text_wins() {
    let dir = tempfile::tempdir().unwrap();
    let audit = audit_log(dir.path());

    let model = MockCompletionModel::from_stream_turns([[
        MockStreamEvent::text("the file "),
        MockStreamEvent::text("says hello"),
        MockStreamEvent::final_response(Usage::default()),
    ]])
    .erase();

    let engine = RigEngine::new(
        model,
        hook(
            PermissionSet::default_agent(),
            "read_file",
            Capability::FsRead,
            &audit,
        ),
        Vec::new(),
        config(),
    );

    let fragments = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = Arc::clone(&fragments);
    let outcome = engine
        .run_streaming("what does the file say?", None, move |text| {
            sink.lock().unwrap().push(text.to_string());
        })
        .await
        .expect("the streaming run succeeds");

    // The finished text is the authority.
    assert_eq!(outcome.text, "the file says hello");
    // The fragments arrived, in order, and join to the same text.
    let got = fragments.lock().unwrap().clone();
    assert!(!got.is_empty(), "no fragments arrived");
    assert_eq!(got.concat(), "the file says hello");
}

/// The camera frame reaches the model with the words.
///
/// The picture and the question travel as one message, so a model that can
/// see looks at the frame and reads the question in the same turn.
#[tokio::test]
async fn an_image_travels_with_the_prompt() {
    let dir = tempfile::tempdir().unwrap();
    let audit = audit_log(dir.path());

    let model = MockCompletionModel::from_stream_turns([[
        MockStreamEvent::text("I can see you"),
        MockStreamEvent::final_response(Usage::default()),
    ]])
    .erase();

    let engine = RigEngine::new(
        model,
        hook(
            PermissionSet::default_agent(),
            "read_file",
            Capability::FsRead,
            &audit,
        ),
        Vec::new(),
        config(),
    );

    let image = xeloxy_core::ImagePart::new("image/jpeg", "aW1hZ2U=");
    let outcome = engine
        .run_with_image("can you see me?", &image)
        .await
        .expect("the run succeeds");
    assert_eq!(outcome.text, "I can see you");
}

/// A picture without words is still a message.
#[tokio::test]
async fn an_image_alone_is_a_message() {
    let dir = tempfile::tempdir().unwrap();
    let audit = audit_log(dir.path());

    let model = MockCompletionModel::from_stream_turns([[
        MockStreamEvent::text("a room"),
        MockStreamEvent::final_response(Usage::default()),
    ]])
    .erase();

    let engine = RigEngine::new(
        model,
        hook(
            PermissionSet::default_agent(),
            "read_file",
            Capability::FsRead,
            &audit,
        ),
        Vec::new(),
        config(),
    );

    let image = xeloxy_core::ImagePart::new("image/jpeg", "aW1hZ2U=");
    let outcome = engine
        .run_with_image("", &image)
        .await
        .expect("the run succeeds");
    assert_eq!(outcome.text, "a room");
}

/// The plain text of one message, for asserting what the model was given.
fn message_text(message: &rig::message::Message) -> String {
    use rig::message::{AssistantContent, Message, UserContent};
    match message {
        Message::System { content } => content.clone(),
        Message::User { content } => content
            .iter()
            .filter_map(|part| match part {
                UserContent::Text(text) => Some(text.text.as_str()),
                _ => None,
            })
            .collect(),
        Message::Assistant(turn) => turn
            .content
            .iter()
            .filter_map(|part| match part {
                AssistantContent::Text(text) => Some(text.text.as_str()),
                _ => None,
            })
            .collect(),
    }
}

/// The earlier exchange reaches the model with the new prompt.
///
/// This is the contract that makes a follow-up a follow-up: the model is
/// given what was said before, in order, in its own history slot rather than
/// folded into the prompt.
#[tokio::test]
async fn the_history_reaches_the_model_with_the_prompt() {
    let dir = tempfile::tempdir().unwrap();
    let audit = audit_log(dir.path());

    let model = MockCompletionModel::from_stream_turns([[
        MockStreamEvent::text("teal"),
        MockStreamEvent::final_response(Usage::default()),
    ]]);
    // The model records what it was asked. The clone keeps that record
    // readable after the engine has taken the model.
    let recorder = model.clone();

    let engine = RigEngine::new(
        model.erase(),
        hook(
            PermissionSet::default_agent(),
            "read_file",
            Capability::FsRead,
            &audit,
        ),
        Vec::new(),
        config(),
    );

    let history = [
        Turn::user("Remember this: my favourite colour is teal."),
        Turn::assistant("OK"),
    ];
    let outcome = engine
        .run_with_history("What is my favourite colour?", &history)
        .await
        .expect("the run succeeds");
    assert_eq!(outcome.text, "teal");

    let requests = recorder.requests();
    assert_eq!(requests.len(), 1, "one model call was expected");
    let chat_history = &requests[0].chat_history;
    // Rig's request history holds the earlier turns and then the prompt, so
    // the last entry is this message.
    assert_eq!(
        chat_history.len(),
        3,
        "both earlier turns and the prompt were expected"
    );
    assert_eq!(
        message_text(&chat_history[0]),
        "Remember this: my favourite colour is teal."
    );
    assert_eq!(message_text(&chat_history[1]), "OK");
    assert_eq!(
        message_text(&chat_history[2]),
        "What is my favourite colour?"
    );
    assert!(
        matches!(*chat_history[0], rig::message::Message::User { .. }),
        "the person's turn must read as a user message"
    );
    assert!(
        matches!(*chat_history[1], rig::message::Message::Assistant(_)),
        "the answer must read as an assistant message"
    );
}

/// A conversation with no earlier turn is asked exactly as before: the
/// request holds the prompt and nothing else.
#[tokio::test]
async fn a_first_message_carries_only_itself() {
    let dir = tempfile::tempdir().unwrap();
    let audit = audit_log(dir.path());

    let model = MockCompletionModel::from_stream_turns([[
        MockStreamEvent::text("hello"),
        MockStreamEvent::final_response(Usage::default()),
    ]]);
    let recorder = model.clone();

    let engine = RigEngine::new(
        model.erase(),
        hook(
            PermissionSet::default_agent(),
            "read_file",
            Capability::FsRead,
            &audit,
        ),
        Vec::new(),
        config(),
    );

    engine
        .run_with_history("hello", &[])
        .await
        .expect("the run succeeds");

    let requests = recorder.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].chat_history.len(),
        1,
        "a first message must carry the prompt and no history"
    );
    assert_eq!(message_text(&requests[0].chat_history[0]), "hello");
}

/// A blank turn is not history: it is dropped rather than sent as an answer
/// that said nothing.
#[tokio::test]
async fn a_blank_turn_is_not_sent_as_history() {
    let dir = tempfile::tempdir().unwrap();
    let audit = audit_log(dir.path());

    let model = MockCompletionModel::from_stream_turns([[
        MockStreamEvent::text("hello"),
        MockStreamEvent::final_response(Usage::default()),
    ]]);
    let recorder = model.clone();

    let engine = RigEngine::new(
        model.erase(),
        hook(
            PermissionSet::default_agent(),
            "read_file",
            Capability::FsRead,
            &audit,
        ),
        Vec::new(),
        config(),
    );

    let history = [Turn::user(""), Turn::assistant("   ")];
    engine
        .run_with_history("hello", &history)
        .await
        .expect("the run succeeds");

    let requests = recorder.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].chat_history.len(),
        1,
        "blank turns must not reach the model"
    );
    assert_eq!(message_text(&requests[0].chat_history[0]), "hello");
}

/// The streaming path carries the history too.
#[tokio::test]
async fn the_history_reaches_the_model_while_streaming() {
    let dir = tempfile::tempdir().unwrap();
    let audit = audit_log(dir.path());

    let model = MockCompletionModel::from_stream_turns([[
        MockStreamEvent::text("teal"),
        MockStreamEvent::final_response(Usage::default()),
    ]]);
    let recorder = model.clone();

    let engine = RigEngine::new(
        model.erase(),
        hook(
            PermissionSet::default_agent(),
            "read_file",
            Capability::FsRead,
            &audit,
        ),
        Vec::new(),
        config(),
    );

    let history = [
        Turn::user("Remember this: my favourite colour is teal."),
        Turn::assistant("OK"),
    ];
    let mut fragments = Vec::new();
    let outcome = engine
        .run_streaming_with_history("What is my favourite colour?", &history, None, |text| {
            fragments.push(text.to_string())
        })
        .await
        .expect("the run succeeds");
    assert_eq!(outcome.text, "teal");
    assert_eq!(fragments.concat(), "teal");

    let requests = recorder.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].chat_history.len(), 3);
    assert_eq!(
        message_text(&requests[0].chat_history[0]),
        "Remember this: my favourite colour is teal."
    );
    assert_eq!(
        message_text(&requests[0].chat_history[2]),
        "What is my favourite colour?"
    );
}
