//! Running a task on the Rig engine.
//!
//! The engine owns no store. It runs one task, reports what happened, and
//! hands the caller the identifiers it needs to bind the run to XELOXY's own
//! task and conversation records. Persistence stays with XELOXY.

use std::sync::{Arc, Mutex};
use std::time::Instant;

use futures_util::StreamExt;
use rig::agent::{Agent, AgentBuilder, AgentRun, MultiTurnStreamItem};
use rig::completion::Usage;
use rig::driver::DynModel;
use rig::message::{
    DocumentSourceKind, Image, ImageMediaType, Message, MimeType, Text, UserContent,
};
use rig::operation::Completion;
use rig::tool::DynamicTool;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use xeloxy_core::{EngineChoice, ImagePart};

use crate::choice::ResolvedEngine;
use crate::error::RigError;
use crate::permission::RigPermissionHook;

/// How a Rig engine is put together.
#[derive(Debug, Clone)]
pub struct RigEngineConfig {
    /// The provider the model belongs to.
    pub provider_id: String,
    /// The model the run uses.
    pub model_id: String,
    /// The wire protocol the provider speaks.
    pub transport: String,
    /// The system prompt.
    pub preamble: Option<String>,
    /// The XELOXY task the run belongs to.
    pub task_id: Option<String>,
    /// The XELOXY conversation the run belongs to.
    pub session_id: Option<String>,
    /// How many model calls the run may make.
    ///
    /// Rig's own default is one call, which is enough for a question but not
    /// for a task that uses a tool: the tool call and the answer that
    /// follows it are two calls.
    pub max_turns: usize,
    /// The reasoning effort the run uses.
    ///
    /// The effort belongs to the model, so it is only sent when the model
    /// accepts that level. It travels as the provider's own
    /// `reasoning_effort` parameter.
    pub effort: Option<String>,
}

impl Default for RigEngineConfig {
    fn default() -> Self {
        Self {
            provider_id: String::new(),
            model_id: String::new(),
            transport: String::new(),
            preamble: None,
            task_id: None,
            session_id: None,
            max_turns: DEFAULT_MAX_TURNS,
            effort: None,
        }
    }
}

/// How many model calls a run may make unless the caller says otherwise.
pub const DEFAULT_MAX_TURNS: usize = 8;

/// Who said one earlier turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnRole {
    User,
    Assistant,
}

/// One earlier turn of the conversation.
///
/// The adapter does not read XELOXY's store, so the caller hands it the
/// history in the shape it needs. Keeping the type here rather than reusing
/// the store's record keeps the crate boundary: the engine adapter depends
/// on the engine, not on the task store.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Turn {
    pub role: TurnRole,
    /// What was said, as the model should read it.
    pub text: String,
}

impl Turn {
    /// Something the person said.
    pub fn user(text: impl Into<String>) -> Self {
        Self {
            role: TurnRole::User,
            text: text.into(),
        }
    }

    /// Something the assistant answered.
    pub fn assistant(text: impl Into<String>) -> Self {
        Self {
            role: TurnRole::Assistant,
            text: text.into(),
        }
    }
}

/// The history as Rig's own message type.
///
/// An empty turn is dropped rather than sent: a model that is given an
/// empty assistant message reads it as an answer that said nothing.
fn history_messages(history: &[Turn]) -> Vec<Message> {
    history
        .iter()
        .filter(|turn| !turn.text.trim().is_empty())
        .map(|turn| match turn.role {
            TurnRole::User => Message::user(turn.text.clone()),
            TurnRole::Assistant => Message::assistant(turn.text.clone()),
        })
        .collect()
}

/// The parts of one user message.
///
/// The words always come first, so a model reads them before it looks at
/// the picture. The image is the frame the camera saw, and it travels as
/// base64 in the shape the provider expects.
fn message_parts(prompt: &str, image: Option<&ImagePart>) -> Vec<UserContent> {
    let mut parts = vec![UserContent::Text(Text::new(prompt))];
    let Some(image) = image else {
        return parts;
    };
    parts.push(UserContent::Image(Image {
        data: DocumentSourceKind::base64(image.base64.clone()),
        media_type: ImageMediaType::from_mime_type(&image.mime_type),
        detail: None,
        native: None,
    }));
    parts
}

/// The provider parameters that carry the reasoning effort.
///
/// The effort is written in the shape the provider expects: the
/// OpenAI-compatible family names it `reasoning_effort`, Anthropic names it
/// `effort`, and Gemini puts the thinking level inside the generation
/// config.
pub fn effort_params(transport: &str, effort: &str) -> serde_json::Map<String, serde_json::Value> {
    let mut params = serde_json::Map::new();
    match transport {
        "anthropic" => {
            params.insert(
                "effort".to_string(),
                serde_json::Value::String(effort.to_string()),
            );
        }
        "gemini" => {
            let level = match effort {
                "none" => "NONE",
                "low" => "LOW",
                "medium" => "MEDIUM",
                "high" => "HIGH",
                other => other,
            };
            params.insert(
                "generationConfig".to_string(),
                serde_json::json!({ "thinkingConfig": { "thinkingLevel": level } }),
            );
        }
        _ => {
            params.insert(
                "reasoning_effort".to_string(),
                serde_json::Value::String(effort.to_string()),
            );
        }
    }
    params
}

/// What one Rig run did.
///
/// The telemetry is the record of which engine ran, what it ran on and how
/// long it took. It is written by XELOXY, not by Rig.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RigTelemetry {
    /// The choice that was configured.
    pub selection: EngineChoice,
    /// The engine that actually ran.
    pub engine: String,
    /// The provider the model belongs to.
    pub provider: String,
    /// The model the run used.
    pub model: String,
    /// The wire protocol the provider speaks.
    pub transport: String,
    /// How long the run took.
    pub duration_ms: u64,
    /// How many tool calls the run executed.
    pub tool_calls: usize,
    /// The Rig run id, bound to the XELOXY task and conversation ids.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rig_run_id: Option<String>,
    /// The XELOXY task id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    /// The XELOXY conversation id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
}

/// The result of one Rig run.
#[derive(Debug, Clone)]
pub struct RigOutcome {
    /// The final answer.
    pub text: String,
    /// The token usage the provider reported.
    pub usage: Usage,
    /// The telemetry for the run.
    pub telemetry: RigTelemetry,
}

/// The Rig engine.
pub struct RigEngine {
    agent: Agent,
    run_id: Arc<Mutex<Option<String>>>,
    config: RigEngineConfig,
}

impl RigEngine {
    /// Build the engine.
    ///
    /// The hook is moved into the agent, so the caller keeps the run id
    /// handle it produced before the move.
    pub fn new(
        model: DynModel<Completion>,
        hook: RigPermissionHook,
        tools: Vec<DynamicTool>,
        config: RigEngineConfig,
    ) -> Self {
        let run_id = hook.run_id_handle();
        let mut builder = AgentBuilder::new(model).add_hook(hook);
        if let Some(preamble) = config.preamble.as_deref() {
            builder = builder.preamble(preamble);
        }
        if !tools.is_empty() {
            builder = builder.dynamic_tools(tools);
        }
        Self {
            agent: builder.build(),
            run_id,
            config,
        }
    }

    /// The configuration the engine was built with.
    pub fn config(&self) -> &RigEngineConfig {
        &self.config
    }

    /// The Rig run id of the last run, once the hook has seen it.
    pub fn run_id(&self) -> Option<String> {
        self.run_id.lock().ok().and_then(|id| id.clone())
    }

    /// Run a prompt to completion.
    pub async fn run(&self, prompt: &str) -> Result<RigOutcome, RigError> {
        self.drive(prompt, &[], None).await
    }

    /// Run a prompt with the conversation that came before it.
    ///
    /// Rig keeps no store, so the history is handed in on every turn. This
    /// is what makes a follow-up a follow-up: without it the model sees the
    /// new prompt alone.
    pub async fn run_with_history(
        &self,
        prompt: &str,
        history: &[Turn],
    ) -> Result<RigOutcome, RigError> {
        self.drive(prompt, history, None).await
    }

    /// Run a prompt to completion, with an image the model can look at.
    ///
    /// The image travels as a second part of the same user message, so the
    /// model reads the words and looks at the picture in one turn.
    pub async fn run_with_image(
        &self,
        prompt: &str,
        image: &ImagePart,
    ) -> Result<RigOutcome, RigError> {
        self.drive_parts(message_parts(prompt, Some(image)), &[], None)
            .await
    }

    /// Run a prompt with an image and the conversation before it.
    pub async fn run_with_image_and_history(
        &self,
        prompt: &str,
        image: &ImagePart,
        history: &[Turn],
    ) -> Result<RigOutcome, RigError> {
        self.drive_parts(message_parts(prompt, Some(image)), history, None)
            .await
    }

    /// Run a prompt, stopping when the token is cancelled.
    ///
    /// A cancelled run reports the cancellation as an error. It is never
    /// reported as a completed run with partial text.
    pub async fn run_cancellable(
        &self,
        prompt: &str,
        cancel: CancellationToken,
    ) -> Result<RigOutcome, RigError> {
        self.drive(prompt, &[], Some(cancel)).await
    }

    /// Run a prompt to completion, reporting each text fragment as it arrives.
    ///
    /// The fragments are provisional: a retried turn's text is discarded and
    /// re-sent, and the final [`RigOutcome`] text is the authority. A caller
    /// that shows the fragments live replaces them with the outcome's text.
    pub async fn run_streaming<F>(
        &self,
        prompt: &str,
        cancel: Option<CancellationToken>,
        on_delta: F,
    ) -> Result<RigOutcome, RigError>
    where
        F: FnMut(&str) + Send,
    {
        self.stream_parts(message_parts(prompt, None), &[], cancel, on_delta)
            .await
    }

    /// Run a prompt with the conversation before it, reporting each fragment.
    pub async fn run_streaming_with_history<F>(
        &self,
        prompt: &str,
        history: &[Turn],
        cancel: Option<CancellationToken>,
        on_delta: F,
    ) -> Result<RigOutcome, RigError>
    where
        F: FnMut(&str) + Send,
    {
        self.stream_parts(message_parts(prompt, None), history, cancel, on_delta)
            .await
    }

    /// Run a prompt with an image, reporting each text fragment as it arrives.
    ///
    /// This is the run a message takes when the camera is on: the words the
    /// person typed and the frame the camera saw travel together.
    pub async fn run_streaming_with_image<F>(
        &self,
        prompt: &str,
        image: &ImagePart,
        cancel: Option<CancellationToken>,
        on_delta: F,
    ) -> Result<RigOutcome, RigError>
    where
        F: FnMut(&str) + Send,
    {
        self.stream_parts(message_parts(prompt, Some(image)), &[], cancel, on_delta)
            .await
    }

    /// Run a prompt with an image and the conversation before it, streaming.
    pub async fn run_streaming_with_image_and_history<F>(
        &self,
        prompt: &str,
        image: &ImagePart,
        history: &[Turn],
        cancel: Option<CancellationToken>,
        on_delta: F,
    ) -> Result<RigOutcome, RigError>
    where
        F: FnMut(&str) + Send,
    {
        self.stream_parts(
            message_parts(prompt, Some(image)),
            history,
            cancel,
            on_delta,
        )
        .await
    }

    /// Resume a run that was suspended earlier.
    ///
    /// The run is the one XELOXY stored in its own checkpoint. Rig keeps no
    /// store of its own.
    pub async fn resume(
        &self,
        run: AgentRun,
        cancel: Option<CancellationToken>,
    ) -> Result<RigOutcome, RigError> {
        let started = Instant::now();
        let mut stream = self
            .agent
            .resume(run)
            .max_turns(self.config.max_turns)
            .stream();
        let outcome = self.collect(&mut stream, cancel, None).await?;
        Ok(self.finish(outcome, started))
    }

    /// Parse a stored Rig run.
    pub fn parse_run(json: &str) -> Result<AgentRun, RigError> {
        serde_json::from_str(json)
            .map_err(|err| RigError::Run(format!("the stored run is unreadable: {err}")))
    }

    /// Serialize a Rig run for storage inside XELOXY's own checkpoint.
    pub fn serialize_run(run: &AgentRun) -> Result<String, RigError> {
        serde_json::to_string(run)
            .map_err(|err| RigError::Run(format!("the run could not be stored: {err}")))
    }

    async fn drive(
        &self,
        prompt: &str,
        history: &[Turn],
        cancel: Option<CancellationToken>,
    ) -> Result<RigOutcome, RigError> {
        self.drive_parts(message_parts(prompt, None), history, cancel)
            .await
    }

    /// Run a message that is made of parts, with or without an image.
    async fn drive_parts(
        &self,
        parts: Vec<UserContent>,
        history: &[Turn],
        cancel: Option<CancellationToken>,
    ) -> Result<RigOutcome, RigError> {
        let started = Instant::now();
        let mut builder = self.agent.prompt(parts).max_turns(self.config.max_turns);
        if let Some(history) = self.run_history(history) {
            builder = builder.history(history);
        }
        if let Some(effort) = self.config.effort.as_deref().filter(|e| !e.is_empty()) {
            builder =
                builder.merge_additional_params(effort_params(&self.config.transport, effort));
        }
        let mut stream = builder.stream();
        let outcome = self.collect(&mut stream, cancel, None).await?;
        Ok(self.finish(outcome, started))
    }

    /// Run a message that is made of parts, reporting each fragment.
    async fn stream_parts<F>(
        &self,
        parts: Vec<UserContent>,
        history: &[Turn],
        cancel: Option<CancellationToken>,
        mut on_delta: F,
    ) -> Result<RigOutcome, RigError>
    where
        F: FnMut(&str) + Send,
    {
        let started = Instant::now();
        let mut builder = self.agent.prompt(parts).max_turns(self.config.max_turns);
        if let Some(history) = self.run_history(history) {
            builder = builder.history(history);
        }
        if let Some(effort) = self.config.effort.as_deref().filter(|e| !e.is_empty()) {
            builder =
                builder.merge_additional_params(effort_params(&self.config.transport, effort));
        }
        let mut stream = builder.stream();
        let outcome = self
            .collect(&mut stream, cancel, Some(&mut on_delta))
            .await?;
        Ok(self.finish(outcome, started))
    }

    /// The history in the shape the runner takes, or nothing when the
    /// conversation has no earlier turn.
    fn run_history(&self, history: &[Turn]) -> Option<Vec<Message>> {
        let messages = history_messages(history);
        (!messages.is_empty()).then_some(messages)
    }

    async fn collect(
        &self,
        stream: &mut rig::agent::StreamingResult,
        cancel: Option<CancellationToken>,
        mut on_delta: Option<&mut (dyn FnMut(&str) + Send)>,
    ) -> Result<Collected, RigError> {
        let mut collected = Collected::default();
        loop {
            let next = match cancel.as_ref() {
                Some(token) => {
                    tokio::select! {
                        biased;
                        _ = token.cancelled() => {
                            return Err(RigError::Run("the run was cancelled".to_string()));
                        }
                        item = stream.next() => item,
                    }
                }
                None => stream.next().await,
            };
            let Some(item) = next else { break };
            match item {
                Ok(MultiTurnStreamItem::ToolExecutionCommitted { .. }) => {
                    collected.tool_calls += 1;
                }
                Ok(MultiTurnStreamItem::StreamAssistantItem(rig::streaming::Item::Event(
                    rig::streaming::StreamEvent::Text { text, .. },
                ))) => {
                    if let Some(sink) = on_delta.as_deref_mut() {
                        if !text.is_empty() {
                            sink(&text);
                        }
                    }
                }
                Ok(MultiTurnStreamItem::FinalResponse(response)) => {
                    collected.text = response.output();
                    collected.usage = response.usage();
                }
                Ok(_) => {}
                Err(err) => return Err(RigError::Run(err.to_string())),
            }
        }
        Ok(collected)
    }

    fn finish(&self, collected: Collected, started: Instant) -> RigOutcome {
        RigOutcome {
            text: collected.text,
            usage: collected.usage,
            telemetry: RigTelemetry {
                selection: EngineChoice::Rig,
                engine: ResolvedEngine::Rig.as_str().to_string(),
                provider: self.config.provider_id.clone(),
                model: self.config.model_id.clone(),
                transport: self.config.transport.clone(),
                duration_ms: started.elapsed().as_millis() as u64,
                tool_calls: collected.tool_calls,
                rig_run_id: self.run_id(),
                task_id: self.config.task_id.clone(),
                session_id: self.config.session_id.clone(),
            },
        }
    }
}

/// What the stream produced.
#[derive(Default)]
struct Collected {
    text: String,
    usage: Usage,
    tool_calls: usize,
}
