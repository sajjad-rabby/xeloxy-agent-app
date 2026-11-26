//! The production transport for the native Windows computer helper.
//!
//! The helper is a short-lived child process that speaks newline-delimited
//! JSON over stdin and stdout.  One helper is started for one native lease,
//! because the helper's selected target, retained capture, cancellation
//! epoch, and interruption state are all process-scoped.  Sharing one helper
//! between leases would let one lease consume another lease's observation.
//!
//! The adapter never exposes the helper's native identity.  The window handle,
//! the process id, and the process start time stay inside this module; the
//! broker only ever sees an adapter-generated opaque session id and a frame
//! id that the helper minted for one particular capture.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde_json::{json, Value};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::process::Child;
use tokio::sync::{oneshot, Mutex as AsyncMutex};
use uuid::Uuid;

use xeloxy_computer::protocol::{
    AppInfo, CaptureResult, CropRect, ErrorCode, Response, WindowIdentity, ZoomResult,
};

use crate::computer_broker::{
    AdapterActRequest, AdapterActResult, AdapterApp, AdapterCleanupResult, AdapterError,
    AdapterErrorCode, AdapterFuture, AdapterImage, AdapterObservation, AdapterObserveRequest,
    AdapterOpenRequest, AdapterOpenResult, AdapterStatus, AdapterZoomRequest, AdapterZoomResult,
    ComputerAction, ComputerAdapter, FrameIdentity,
};

/// The largest helper request line the adapter writes.
pub const MAX_HELPER_REQUEST_BYTES: usize = 1_048_576;

/// The largest helper response line the adapter reads.
///
/// A response may carry a base64 PNG, so the response bound is deliberately
/// separate from the request bound and is sized for one 8 MiB decoded image
/// plus its base64 expansion and the JSON envelope.
pub const MAX_HELPER_RESPONSE_BYTES: usize = 16 * 1024 * 1024;

/// The largest decoded PNG the adapter accepts from the helper.
pub const MAX_HELPER_IMAGE_BYTES: usize = 8 * 1024 * 1024;

/// How long a helper is given to exit after its stdin reaches EOF.
const HELPER_EXIT_TIMEOUT: Duration = Duration::from_secs(10);

/// The adapter id used by the production Windows helper.
pub const WINDOWS_ADAPTER_ID: &str = "windows-helper";

/// One helper child process and the requests that are waiting for it.
struct LeaseProcess {
    /// The opaque, adapter-generated handle for this native session.
    native_session_id: String,
    /// The helper's stdin.  Dropping it closes the pipe, which is how the
    /// helper learns that it should finish its cleanup and exit.
    stdin: AsyncMutex<Option<Box<dyn AsyncWrite + Send + Unpin>>>,
    /// The helper's child process, kept so it can be reaped.
    child: AsyncMutex<Option<Child>>,
    /// Requests that are waiting for a response, keyed by request id.
    pending: AsyncMutex<HashMap<String, oneshot::Sender<Response>>>,
    /// The next request id for this helper.
    next_request_id: AtomicU64,
    /// Set when the helper's output stream failed or ended.
    dead: AtomicBool,
    /// The stable native target this helper was asked to focus.
    target: AsyncMutex<Option<WindowIdentity>>,
    /// The result of the cleanup, kept so a repeated retry reports the same
    /// answer instead of pretending the helper vanished without confirming.
    cleanup_result: AsyncMutex<Option<AdapterCleanupResult>>,
}

impl LeaseProcess {
    fn new(native_session_id: String) -> Self {
        Self {
            native_session_id,
            stdin: AsyncMutex::new(None),
            child: AsyncMutex::new(None),
            pending: AsyncMutex::new(HashMap::new()),
            next_request_id: AtomicU64::new(1),
            dead: AtomicBool::new(false),
            target: AsyncMutex::new(None),
            cleanup_result: AsyncMutex::new(None),
        }
    }

    /// Build a session around in-memory streams.
    ///
    /// The production path always uses a child process.  This constructor
    /// exists so the protocol itself — correlation, bounds, and failure
    /// handling — can be tested without a helper binary.
    #[cfg(test)]
    async fn with_streams(
        native_session_id: String,
        stdin: Box<dyn AsyncWrite + Send + Unpin>,
        stdout: Box<dyn AsyncRead + Send + Unpin>,
    ) -> Arc<Self> {
        let session = Arc::new(Self::new(native_session_id));
        *session.stdin.lock().await = Some(stdin);
        let reader_session = Arc::clone(&session);
        tokio::spawn(async move {
            reader_task(reader_session, Box::new(stdout)).await;
        });
        session
    }

    fn is_dead(&self) -> bool {
        self.dead.load(Ordering::SeqCst)
    }

    async fn fail_pending(&self, message: &str) {
        let mut pending = self.pending.lock().await;
        for (_, sender) in pending.drain() {
            let _ = sender.send(Response::failure(
                None,
                xeloxy_computer::protocol::HelperError::new(
                    ErrorCode::DispatchUncertain,
                    message.to_owned(),
                ),
            ));
        }
    }

    /// Send one command and wait for its correlated response.
    async fn request(&self, command: Value) -> Result<Response, AdapterError> {
        if self.is_dead() {
            return Err(AdapterError::new(
                AdapterErrorCode::Unavailable,
                "the native helper is no longer running",
            ));
        }

        let request_id = format!("r{}", self.next_request_id.fetch_add(1, Ordering::SeqCst));
        let mut envelope = command;
        if let Some(object) = envelope.as_object_mut() {
            object.insert("id".to_owned(), Value::String(request_id.clone()));
        }
        let mut line = serde_json::to_vec(&envelope).map_err(|error| {
            AdapterError::new(
                AdapterErrorCode::InvalidArguments,
                format!("the helper request could not be encoded: {error}"),
            )
        })?;
        line.push(b'\n');
        if line.len() > MAX_HELPER_REQUEST_BYTES {
            return Err(AdapterError::new(
                AdapterErrorCode::InvalidArguments,
                format!(
                    "the helper request is {} bytes, above the {} byte limit",
                    line.len(),
                    MAX_HELPER_REQUEST_BYTES
                ),
            ));
        }

        let (sender, receiver) = oneshot::channel();
        self.pending.lock().await.insert(request_id.clone(), sender);

        let write = {
            let mut guard = self.stdin.lock().await;
            match guard.as_mut() {
                Some(stdin) => {
                    if let Err(error) = stdin.write_all(&line).await {
                        Err(error)
                    } else {
                        stdin.flush().await
                    }
                }
                None => Err(std::io::Error::new(
                    std::io::ErrorKind::BrokenPipe,
                    "the native helper's input is closed",
                )),
            }
        };
        if let Err(error) = write {
            self.pending.lock().await.remove(&request_id);
            self.dead.store(true, Ordering::SeqCst);
            return Err(AdapterError::new(
                AdapterErrorCode::Unavailable,
                format!("the native helper could not be reached: {error}"),
            ));
        }

        match receiver.await {
            Ok(response) => Ok(response),
            Err(_) => {
                self.pending.lock().await.remove(&request_id);
                Err(AdapterError::new(
                    AdapterErrorCode::Unavailable,
                    "the native helper closed before it answered",
                ))
            }
        }
    }
}

/// The production Windows adapter.
pub struct NdjsonComputerAdapter {
    adapter_id: String,
    helper_path: PathBuf,
    sessions: AsyncMutex<HashMap<String, Arc<LeaseProcess>>>,
}

impl NdjsonComputerAdapter {
    /// Create an adapter that starts `helper_path` for every lease.
    pub fn new(adapter_id: impl Into<String>, helper_path: impl Into<PathBuf>) -> Self {
        Self {
            adapter_id: adapter_id.into(),
            helper_path: helper_path.into(),
            sessions: AsyncMutex::new(HashMap::new()),
        }
    }

    /// Create the production adapter using the helper that sits next to the
    /// running executable.
    pub fn windows_default() -> Self {
        Self::new(WINDOWS_ADAPTER_ID, default_helper_path())
    }

    /// The path of the helper this adapter starts.
    pub fn helper_path(&self) -> &Path {
        &self.helper_path
    }

    /// The number of helper processes this adapter currently owns.
    pub async fn live_session_count(&self) -> usize {
        self.sessions.lock().await.len()
    }

    /// Stop every helper this adapter owns and report whether each one
    /// confirmed its cleanup.
    ///
    /// The application shutdown path calls this so a helper process is never
    /// left running after the UI has gone away.
    pub async fn shutdown_all(&self) -> Vec<(String, bool)> {
        let sessions: Vec<Arc<LeaseProcess>> =
            self.sessions.lock().await.values().cloned().collect();
        let mut results = Vec::with_capacity(sessions.len());
        for session in sessions {
            let native_session_id = session.native_session_id.clone();
            let cleanup = self
                .cleanup_process(&session)
                .await
                .unwrap_or(AdapterCleanupResult {
                    terminated: false,
                    cleanup_confirmed: false,
                });
            results.push((
                native_session_id,
                cleanup.terminated && cleanup.cleanup_confirmed,
            ));
        }
        self.sessions.lock().await.clear();
        results
    }

    /// Start one helper process and wire up its reader task.
    async fn spawn_helper(&self) -> Result<Arc<LeaseProcess>, AdapterError> {
        if !self.helper_path.exists() {
            return Err(AdapterError::clean(
                AdapterErrorCode::Unavailable,
                format!(
                    "the native computer helper is missing at {}",
                    self.helper_path.display()
                ),
            ));
        }

        let mut command = helper_command(&self.helper_path);

        let mut child = command.spawn().map_err(|error| {
            AdapterError::clean(
                AdapterErrorCode::Unavailable,
                format!("the native computer helper could not be started: {error}"),
            )
        })?;
        let stdin = child.stdin.take().ok_or_else(|| {
            AdapterError::clean(
                AdapterErrorCode::Unavailable,
                "the native computer helper did not open its input stream",
            )
        })?;
        let stdout = child.stdout.take().ok_or_else(|| {
            AdapterError::clean(
                AdapterErrorCode::Unavailable,
                "the native computer helper did not open its output stream",
            )
        })?;

        let session = Arc::new(LeaseProcess::new(format!("native-{}", Uuid::new_v4())));
        *session.stdin.lock().await = Some(Box::new(stdin));
        *session.child.lock().await = Some(child);

        let reader_session = Arc::clone(&session);
        tokio::spawn(async move {
            reader_task(reader_session, Box::new(stdout)).await;
        });
        Ok(session)
    }

    /// Finish one helper: ask it to close, close its input, and wait for the
    /// child to exit.
    ///
    /// The lease is only released when the child is gone *and* it confirmed
    /// its native cleanup.  A helper that exits with a failure code leaves
    /// the lease reserved so the trusted cleanup-retry path can finish.
    async fn cleanup_process(
        &self,
        session: &Arc<LeaseProcess>,
    ) -> Result<AdapterCleanupResult, AdapterError> {
        if let Some(existing) = session.cleanup_result.lock().await.clone() {
            return Ok(existing);
        }

        // The close response is best effort.  It is not proof of termination.
        let _ = session.request(json!({ "command": "close" })).await;

        // Closing stdin is what actually tells the helper to finish.
        {
            let mut guard = session.stdin.lock().await;
            guard.take();
        }

        let mut guard = session.child.lock().await;
        let Some(mut child) = guard.take() else {
            let result = AdapterCleanupResult {
                terminated: true,
                cleanup_confirmed: false,
            };
            *session.cleanup_result.lock().await = Some(result.clone());
            return Ok(result);
        };

        let status = match tokio::time::timeout(HELPER_EXIT_TIMEOUT, child.wait()).await {
            Ok(Ok(status)) => Some(status),
            Ok(Err(_)) | Err(_) => None,
        };

        let result = match status {
            Some(status) => AdapterCleanupResult {
                terminated: true,
                cleanup_confirmed: status.success(),
            },
            None => {
                // The helper did not exit in time.  It is killed and reaped,
                // but its cleanup was never confirmed.
                let _ = child.start_kill();
                let _ = child.wait().await;
                AdapterCleanupResult {
                    terminated: true,
                    cleanup_confirmed: false,
                }
            }
        };
        *session.cleanup_result.lock().await = Some(result.clone());
        Ok(result)
    }

    async fn session(&self, native_session_id: &str) -> Result<Arc<LeaseProcess>, AdapterError> {
        self.sessions
            .lock()
            .await
            .get(native_session_id)
            .cloned()
            .ok_or_else(|| {
                AdapterError::new(
                    AdapterErrorCode::Unavailable,
                    "the native session is not known to this adapter",
                )
            })
    }

    async fn target(&self, session: &Arc<LeaseProcess>) -> Result<WindowIdentity, AdapterError> {
        session.target.lock().await.clone().ok_or_else(|| {
            AdapterError::new(
                AdapterErrorCode::FocusLost,
                "the native session has no focused target",
            )
        })
    }

    /// Choose the window that matches the requested app.
    ///
    /// The helper deliberately owns no process-execution surface, so an open
    /// selects a window that is already running.  The match is exact on the
    /// executable file name or on the window title, and it is case
    /// insensitive.
    fn choose_target(apps: &[AppInfo], app: &str) -> Option<WindowIdentity> {
        let wanted = app.trim();
        if wanted.is_empty() {
            return None;
        }
        let wanted_lower = wanted.to_ascii_lowercase();
        let file_stem = std::path::Path::new(wanted)
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_else(|| wanted_lower.clone());

        apps.iter()
            .find(|candidate| {
                let executable = std::path::Path::new(&candidate.executable_path)
                    .file_stem()
                    .map(|stem| stem.to_string_lossy().to_ascii_lowercase())
                    .unwrap_or_default();
                executable == file_stem
                    || candidate.title.to_ascii_lowercase() == wanted_lower
                    || candidate.executable_path.to_ascii_lowercase() == wanted_lower
            })
            .map(|candidate| candidate.target.clone())
    }
}

/// Read the helper's output and route each response to its request.
///
/// A response that cannot be correlated, or that is not valid JSON, is a
/// protocol failure: the helper is marked dead and every waiting request is
/// failed rather than left hanging.
async fn reader_task(session: Arc<LeaseProcess>, stdout: Box<dyn AsyncRead + Send + Unpin>) {
    let mut stdout = BufReader::new(stdout);
    loop {
        let line = match read_bounded_line(&mut stdout, MAX_HELPER_RESPONSE_BYTES).await {
            Ok(Some(line)) => line,
            Ok(None) => break,
            Err(message) => {
                session.dead.store(true, Ordering::SeqCst);
                session.fail_pending(&message).await;
                return;
            }
        };
        if line.trim().is_empty() {
            continue;
        }
        let response: Response = match serde_json::from_str(&line) {
            Ok(response) => response,
            Err(error) => {
                session.dead.store(true, Ordering::SeqCst);
                session
                    .fail_pending(&format!("the native helper returned invalid JSON: {error}"))
                    .await;
                return;
            }
        };
        let Some(response_id) = response.id.clone() else {
            session.dead.store(true, Ordering::SeqCst);
            session
                .fail_pending("the native helper returned a response without an id")
                .await;
            return;
        };
        let sender = session.pending.lock().await.remove(&response_id);
        match sender {
            Some(sender) => {
                let _ = sender.send(response);
            }
            None => {
                session.dead.store(true, Ordering::SeqCst);
                session
                    .fail_pending("the native helper returned an unknown response id")
                    .await;
                return;
            }
        }
    }
    session.dead.store(true, Ordering::SeqCst);
    session
        .fail_pending("the native helper closed its output stream")
        .await;
}

/// Read one newline-delimited response, refusing a line above `limit`.
async fn read_bounded_line<R>(reader: &mut R, limit: usize) -> Result<Option<String>, String>
where
    R: AsyncBufRead + Unpin,
{
    let mut buffer: Vec<u8> = Vec::new();
    loop {
        let available = match reader.fill_buf().await {
            Ok(bytes) => bytes,
            Err(error) => {
                return Err(format!(
                    "the native helper's output could not be read: {error}"
                ))
            }
        };
        if available.is_empty() {
            if buffer.is_empty() {
                return Ok(None);
            }
            return Err("the native helper ended in the middle of a response".to_owned());
        }
        match available.iter().position(|byte| *byte == b'\n') {
            Some(index) => {
                if buffer.len() + index + 1 > limit {
                    return Err(format!(
                        "the native helper's response is above the {limit} byte limit"
                    ));
                }
                buffer.extend_from_slice(&available[..index]);
                reader.consume(index + 1);
                return String::from_utf8(buffer)
                    .map(Some)
                    .map_err(|_| "the native helper's response is not valid UTF-8".to_owned());
            }
            None => {
                let count = available.len();
                if buffer.len() + count > limit {
                    return Err(format!(
                        "the native helper's response is above the {limit} byte limit"
                    ));
                }
                buffer.extend_from_slice(available);
                reader.consume(count);
            }
        }
    }
}

/// Turn a helper error response into an adapter error.
fn map_helper_error(response: &Response) -> AdapterError {
    let Some(error) = response.error.as_ref() else {
        return AdapterError::new(
            AdapterErrorCode::DispatchUncertain,
            "the native helper reported a failure without an error payload",
        );
    };
    let code = match error.code {
        ErrorCode::InvalidArguments | ErrorCode::UnsupportedAction => {
            AdapterErrorCode::InvalidArguments
        }
        ErrorCode::TargetUnknown | ErrorCode::TargetClosed => AdapterErrorCode::WindowClosed,
        ErrorCode::TargetMoved => AdapterErrorCode::WindowMoved,
        ErrorCode::ObservationRequired | ErrorCode::ObservationExpired | ErrorCode::OutOfBounds => {
            AdapterErrorCode::InvalidArguments
        }
        ErrorCode::PersonInterrupted | ErrorCode::Cancelled => AdapterErrorCode::PersonInterrupted,
        ErrorCode::DispatchUncertain | ErrorCode::CleanupPending => {
            AdapterErrorCode::DispatchUncertain
        }
        ErrorCode::UnsupportedPlatform => AdapterErrorCode::Unavailable,
    };
    let may_have_acted = error
        .details
        .get("may_have_acted")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut mapped = if may_have_acted {
        AdapterError::uncertain(code, error.message.clone())
    } else {
        AdapterError::new(code, error.message.clone())
    };
    if let Some(actions_replayed) = error
        .details
        .get("actions_replayed")
        .and_then(Value::as_bool)
    {
        mapped.actions_replayed = actions_replayed;
    }
    mapped
}

/// Decode the base64 PNG carried by a helper response.
fn decode_png(encoded: &str) -> Result<Vec<u8>, AdapterError> {
    let decoded = BASE64.decode(encoded.as_bytes()).map_err(|error| {
        AdapterError::new(
            AdapterErrorCode::DispatchUncertain,
            format!("the native helper's image is not valid base64: {error}"),
        )
    })?;
    if decoded.len() > MAX_HELPER_IMAGE_BYTES {
        return Err(AdapterError::new(
            AdapterErrorCode::DispatchUncertain,
            format!(
                "the native helper's image is {} bytes, above the {} byte limit",
                decoded.len(),
                MAX_HELPER_IMAGE_BYTES
            ),
        ));
    }
    Ok(decoded)
}

/// Map a broker action onto the helper's wire action.
fn to_helper_action(action: &ComputerAction) -> Value {
    match action {
        ComputerAction::Click { point } => json!({"action": "click", "x": point.x, "y": point.y}),
        ComputerAction::DoubleClick { point } => {
            json!({"action": "double_click", "x": point.x, "y": point.y})
        }
        ComputerAction::TripleClick { point } => {
            json!({"action": "triple_click", "x": point.x, "y": point.y})
        }
        ComputerAction::RightClick { point } => {
            json!({"action": "right_click", "x": point.x, "y": point.y})
        }
        ComputerAction::Move { point } => json!({"action": "move", "x": point.x, "y": point.y}),
        ComputerAction::Scroll {
            point,
            delta_x,
            delta_y,
        } => json!({
            "action": "scroll",
            "x": point.x,
            "y": point.y,
            "delta_x": delta_x,
            "delta_y": delta_y,
        }),
        ComputerAction::Drag { points } => json!({
            "action": "drag",
            "points": points.iter().map(|point| json!({"x": point.x, "y": point.y})).collect::<Vec<_>>(),
            "duration_ms": 100,
        }),
        ComputerAction::Type { text } => json!({"action": "type", "text": text}),
        ComputerAction::Key { key } => json!({"action": "key", "key": key}),
        ComputerAction::Wait { duration_ms } => {
            json!({"action": "wait", "duration_ms": duration_ms})
        }
    }
}

/// Build the public app id for one helper app.
///
/// The id is derived from the executable's file name when there is one, so
/// the same application keeps the same id between calls.  The window handle,
/// the process id and the process start time never appear in it.
fn public_app_id(app: &AppInfo) -> String {
    let stem = std::path::Path::new(&app.executable_path)
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_default();
    let source = if stem.trim().is_empty() {
        app.title.as_str()
    } else {
        stem.as_str()
    };
    let mut id = String::with_capacity(source.len());
    let mut separator = false;
    for character in source.chars() {
        if character.is_ascii_alphanumeric() {
            id.push(character.to_ascii_lowercase());
            separator = false;
        } else if !separator && !id.is_empty() {
            id.push('-');
            separator = true;
        }
    }
    while id.ends_with('-') {
        id.pop();
    }
    if id.is_empty() {
        "app".to_owned()
    } else {
        id
    }
}

/// Read one field out of a helper's result object.
fn result_field<'a>(result: &'a Value, key: &str) -> Option<&'a Value> {
    result.get(key)
}

impl ComputerAdapter for NdjsonComputerAdapter {
    fn adapter_id(&self) -> &str {
        &self.adapter_id
    }

    fn computer_id(&self) -> String {
        "local-windows".to_owned()
    }

    fn discover<'a>(&'a self) -> AdapterFuture<'a, Result<Vec<AdapterApp>, AdapterError>> {
        Box::pin(async move {
            // Discovery is read-only, so it runs on a short-lived helper that
            // never focuses a window and never owns a lease.  The helper is
            // reaped before the answer is returned.
            let session = self.spawn_helper().await?;
            let response = session.request(json!({ "command": "apps" })).await;
            let apps = match response {
                Ok(response) if response.ok => {
                    let result = response.result.unwrap_or(Value::Null);
                    let listed: Vec<AppInfo> =
                        serde_json::from_value(result.get("apps").cloned().unwrap_or(Value::Null))
                            .map_err(|error| {
                                AdapterError::new(
                                    AdapterErrorCode::DispatchUncertain,
                                    format!(
                                        "the native helper's app list could not be read: {error}"
                                    ),
                                )
                            })?;
                    listed
                        .iter()
                        .map(|app| AdapterApp {
                            app_id: public_app_id(app),
                            title: app.title.clone(),
                        })
                        .collect()
                }
                Ok(response) => return Err(map_helper_error(&response)),
                Err(error) => return Err(error),
            };
            let cleanup = self
                .cleanup_process(&session)
                .await
                .unwrap_or(AdapterCleanupResult {
                    terminated: false,
                    cleanup_confirmed: false,
                });
            if !cleanup.terminated {
                return Err(AdapterError::uncertain(
                    AdapterErrorCode::Unavailable,
                    "the discovery helper did not exit",
                ));
            }
            Ok(apps)
        })
    }

    fn open<'a>(
        &'a self,
        request: AdapterOpenRequest,
    ) -> AdapterFuture<'a, Result<AdapterOpenResult, AdapterError>> {
        Box::pin(async move {
            let session = self.spawn_helper().await?;
            let native_session_id = session.native_session_id.clone();

            // The helper is running now.  Any failure from here on has to say
            // whether the helper is still alive, so the broker can either
            // release the computer or keep it reserved.
            let opened = self.open_with_helper(&session, &request).await;
            match opened {
                Ok(()) => {
                    self.sessions
                        .lock()
                        .await
                        .insert(native_session_id.clone(), Arc::clone(&session));
                    Ok(AdapterOpenResult { native_session_id })
                }
                Err(error) => {
                    let cleanup =
                        self.cleanup_process(&session)
                            .await
                            .unwrap_or(AdapterCleanupResult {
                                terminated: false,
                                cleanup_confirmed: false,
                            });
                    if cleanup.terminated && cleanup.cleanup_confirmed {
                        Err(AdapterError::clean(error.code, error.message))
                    } else {
                        Err(AdapterError::with_native_session(
                            error.code,
                            native_session_id,
                            error.message,
                        ))
                    }
                }
            }
        })
    }

    fn observe<'a>(
        &'a self,
        request: AdapterObserveRequest,
    ) -> AdapterFuture<'a, Result<AdapterObservation, AdapterError>> {
        Box::pin(async move {
            let session = self.session(&request.native_session_id).await?;
            let target = self.target(&session).await?;
            let response = session
                .request(json!({
                    "command": "capture",
                    "target": target,
                }))
                .await?;
            if !response.ok {
                return Err(map_helper_error(&response));
            }
            let result = response.result.ok_or_else(|| {
                AdapterError::new(
                    AdapterErrorCode::DispatchUncertain,
                    "the native helper returned a capture without a result",
                )
            })?;
            let capture: CaptureResult = serde_json::from_value(result).map_err(|error| {
                AdapterError::new(
                    AdapterErrorCode::DispatchUncertain,
                    format!("the native helper's capture could not be read: {error}"),
                )
            })?;
            let png = decode_png(&capture.png_base64)?;
            Ok(AdapterObservation {
                frame: FrameIdentity {
                    window_id: session.native_session_id.clone(),
                    frame_id: capture.frame_id,
                    width: capture.width,
                    height: capture.height,
                },
                image: Some(AdapterImage { png }),
            })
        })
    }

    fn act<'a>(
        &'a self,
        request: AdapterActRequest,
    ) -> AdapterFuture<'a, Result<AdapterActResult, AdapterError>> {
        Box::pin(async move {
            let session = self.session(&request.native_session_id).await?;
            let target = self.target(&session).await?;
            let actions = request
                .actions
                .iter()
                .map(to_helper_action)
                .collect::<Vec<_>>();
            let response = session
                .request(json!({
                    "command": "input",
                    "target": target,
                    "frame_id": request.frame.frame_id,
                    "actions": actions,
                }))
                .await?;
            if !response.ok {
                return Err(map_helper_error(&response));
            }
            let result = response.result.unwrap_or(Value::Null);
            let actions_applied = result_field(&result, "actions_applied")
                .and_then(Value::as_u64)
                .unwrap_or(0) as usize;
            Ok(AdapterActResult {
                acted: actions_applied > 0,
                // An action changes what is on the screen, so the caller has
                // to observe again before it acts on new coordinates.
                mapping_changed: actions_applied > 0,
                actions_applied,
            })
        })
    }

    fn zoom<'a>(
        &'a self,
        request: AdapterZoomRequest,
    ) -> AdapterFuture<'a, Result<AdapterZoomResult, AdapterError>> {
        Box::pin(async move {
            let session = self.session(&request.native_session_id).await?;
            let target = self.target(&session).await?;
            let rect = CropRect {
                x: request.rect.x,
                y: request.rect.y,
                width: request.rect.width,
                height: request.rect.height,
            };
            let response = session
                .request(json!({
                    "command": "zoom",
                    "target": target,
                    "source_frame_id": request.source_frame.frame_id,
                    "rect": rect,
                }))
                .await?;
            if !response.ok {
                return Err(map_helper_error(&response));
            }
            let result = response.result.ok_or_else(|| {
                AdapterError::new(
                    AdapterErrorCode::DispatchUncertain,
                    "the native helper returned a zoom without a result",
                )
            })?;
            let zoom: ZoomResult = serde_json::from_value(result).map_err(|error| {
                AdapterError::new(
                    AdapterErrorCode::DispatchUncertain,
                    format!("the native helper's zoom could not be read: {error}"),
                )
            })?;
            if zoom.source_frame_id != request.source_frame.frame_id {
                return Err(AdapterError::new(
                    AdapterErrorCode::DispatchUncertain,
                    "the native helper cropped a different frame than the one that was observed",
                ));
            }
            let png = decode_png(&zoom.png_base64)?;
            Ok(AdapterZoomResult {
                frame: FrameIdentity {
                    window_id: session.native_session_id.clone(),
                    frame_id: zoom.frame_id,
                    width: zoom.width,
                    height: zoom.height,
                },
                image: AdapterImage { png },
                mapping_changed: false,
            })
        })
    }

    fn status<'a>(
        &'a self,
        native_session_id: &'a str,
    ) -> AdapterFuture<'a, Result<AdapterStatus, AdapterError>> {
        Box::pin(async move {
            let session = self.session(native_session_id).await?;
            let response = session.request(json!({ "command": "status" })).await?;
            if !response.ok {
                return Err(map_helper_error(&response));
            }
            let result = response.result.unwrap_or(Value::Null);
            let can_continue = result_field(&result, "continuation_possible")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let phase = result_field(&result, "phase")
                .and_then(Value::as_str)
                .unwrap_or("ready");
            Ok(AdapterStatus {
                can_continue,
                paused: phase == "paused",
            })
        })
    }

    fn pause<'a>(
        &'a self,
        native_session_id: &'a str,
    ) -> AdapterFuture<'a, Result<(), AdapterError>> {
        Box::pin(async move {
            let session = self.session(native_session_id).await?;
            let response = session.request(json!({ "command": "pause" })).await?;
            if response.ok {
                Ok(())
            } else {
                Err(map_helper_error(&response))
            }
        })
    }

    fn resume<'a>(
        &'a self,
        native_session_id: &'a str,
    ) -> AdapterFuture<'a, Result<(), AdapterError>> {
        Box::pin(async move {
            let session = self.session(native_session_id).await?;
            let response = session.request(json!({ "command": "resume" })).await?;
            if response.ok {
                Ok(())
            } else {
                Err(map_helper_error(&response))
            }
        })
    }

    fn close<'a>(
        &'a self,
        native_session_id: &'a str,
    ) -> AdapterFuture<'a, Result<(), AdapterError>> {
        Box::pin(async move {
            let session = self.session(native_session_id).await?;
            let response = session.request(json!({ "command": "close" })).await?;
            if response.ok {
                Ok(())
            } else {
                Err(map_helper_error(&response))
            }
        })
    }

    fn cleanup<'a>(
        &'a self,
        native_session_id: &'a str,
    ) -> AdapterFuture<'a, Result<AdapterCleanupResult, AdapterError>> {
        Box::pin(async move {
            let session = self.session(native_session_id).await?;
            let result = self.cleanup_process(&session).await;
            self.sessions.lock().await.remove(native_session_id);
            result
        })
    }

    fn abort_input<'a>(
        &'a self,
        native_session_id: &'a str,
    ) -> AdapterFuture<'a, Result<(), AdapterError>> {
        Box::pin(async move {
            let session = self.session(native_session_id).await?;
            let response = session.request(json!({ "command": "cancel" })).await?;
            if response.ok {
                Ok(())
            } else {
                Err(map_helper_error(&response))
            }
        })
    }

    fn shutdown_all<'a>(&'a self) -> AdapterFuture<'a, Vec<(String, bool)>> {
        Box::pin(async move { NdjsonComputerAdapter::shutdown_all(self).await })
    }
}

impl NdjsonComputerAdapter {
    /// Select and focus the requested app inside one helper.
    async fn open_with_helper(
        &self,
        session: &Arc<LeaseProcess>,
        request: &AdapterOpenRequest,
    ) -> Result<(), AdapterError> {
        let response = session.request(json!({ "command": "apps" })).await?;
        if !response.ok {
            return Err(map_helper_error(&response));
        }
        let result = response.result.unwrap_or(Value::Null);
        let apps: Vec<AppInfo> = serde_json::from_value(
            result.get("apps").cloned().unwrap_or(Value::Null),
        )
        .map_err(|error| {
            AdapterError::new(
                AdapterErrorCode::DispatchUncertain,
                format!("the native helper's app list could not be read: {error}"),
            )
        })?;
        let target = Self::choose_target(&apps, &request.app).ok_or_else(|| {
            AdapterError::new(
                AdapterErrorCode::WindowClosed,
                format!(
                    "no running window matched the requested app {:?}",
                    request.app
                ),
            )
        })?;
        let response = session
            .request(json!({
                "command": "focus",
                "target": target,
            }))
            .await?;
        if !response.ok {
            return Err(map_helper_error(&response));
        }
        *session.target.lock().await = Some(target);
        Ok(())
    }
}

/// The path of the helper that sits next to the running executable.
pub fn default_helper_path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| {
            exe.parent()
                .map(|folder| folder.join("xeloxy-computer.exe"))
        })
        .unwrap_or_else(|| PathBuf::from("xeloxy-computer.exe"))
}

/// Build the command that starts one helper process.
///
/// The helper talks to XELOXY over its standard streams and nothing else.
/// It is therefore given no credential of any kind: the bridge's bearer
/// value is removed from its environment even on the unlikely path that the
/// process that starts it already holds one. A helper that could reach the
/// bridge could act on the desktop without the broker deciding who may do
/// what, which is exactly the authority the broker exists to hold.
fn helper_command(path: &std::path::Path) -> tokio::process::Command {
    let mut command = tokio::process::Command::new(path);
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .env_remove(crate::computer_bridge::BRIDGE_URL_ENV)
        .env_remove(crate::computer_bridge::BRIDGE_TOKEN_ENV);
    #[cfg(windows)]
    {
        // The helper must not open a console window of its own.
        command.creation_flags(0x0800_0000);
    }
    command
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::computer_broker::AdapterRecovery;
    use tokio::io::duplex;

    /// A scripted helper: the test reads the requests the adapter writes and
    /// writes the responses the adapter reads.
    struct Script {
        requests: BufReader<tokio::io::DuplexStream>,
        responses: tokio::io::DuplexStream,
    }

    async fn script() -> (Script, Arc<LeaseProcess>) {
        let (request_writer, request_reader) = duplex(256 * 1024);
        let (response_writer, response_reader) = duplex(256 * 1024);
        let session = LeaseProcess::with_streams(
            "native-test".to_owned(),
            Box::new(request_writer),
            Box::new(response_reader),
        )
        .await;
        (
            Script {
                requests: BufReader::new(request_reader),
                responses: response_writer,
            },
            session,
        )
    }

    async fn read_request(script: &mut Script) -> Value {
        let mut line = String::new();
        let read = script
            .requests
            .read_line(&mut line)
            .await
            .expect("the request reads");
        assert!(read > 0, "the adapter did not write a request");
        serde_json::from_str(line.trim()).expect("the request is JSON")
    }

    async fn write_response(script: &mut Script, value: Value) {
        let mut line = serde_json::to_vec(&value).expect("the response encodes");
        line.push(b'\n');
        script
            .responses
            .write_all(&line)
            .await
            .expect("the response writes");
    }

    #[tokio::test]
    async fn responses_are_correlated_by_id_even_when_they_arrive_out_of_order() {
        let (mut script, session) = script().await;

        let first_session = Arc::clone(&session);
        let first =
            tokio::spawn(async move { first_session.request(json!({ "command": "apps" })).await });
        let second_session = Arc::clone(&session);
        let second =
            tokio::spawn(
                async move { second_session.request(json!({ "command": "status" })).await },
            );

        let first_request = read_request(&mut script).await;
        let second_request = read_request(&mut script).await;
        let first_id = first_request["id"].as_str().expect("an id").to_owned();
        let second_id = second_request["id"].as_str().expect("an id").to_owned();
        assert_ne!(first_id, second_id);

        // The helper answers the second request first.
        write_response(
            &mut script,
            json!({"id": second_id, "ok": true, "result": {"which": "second"}}),
        )
        .await;
        write_response(
            &mut script,
            json!({"id": first_id, "ok": true, "result": {"which": "first"}}),
        )
        .await;

        let first_response = first.await.expect("the task joins").expect("a response");
        let second_response = second.await.expect("the task joins").expect("a response");
        assert_eq!(first_response.result.expect("a result")["which"], "first");
        assert_eq!(second_response.result.expect("a result")["which"], "second");
    }

    #[tokio::test]
    async fn an_unknown_response_id_is_a_protocol_failure() {
        let (mut script, session) = script().await;
        let pending = tokio::spawn({
            let session = Arc::clone(&session);
            async move { session.request(json!({ "command": "apps" })).await }
        });
        let _request = read_request(&mut script).await;
        write_response(
            &mut script,
            json!({"id": "not-the-request", "ok": true, "result": {}}),
        )
        .await;

        let response = pending.await.expect("the task joins").expect("a response");
        assert!(!response.ok);
        // The helper is now considered dead, so no further request is sent.
        let error = session
            .request(json!({ "command": "status" }))
            .await
            .expect_err("a dead helper refuses new work");
        assert_eq!(error.code, AdapterErrorCode::Unavailable);
    }

    #[tokio::test]
    async fn a_response_without_an_id_is_a_protocol_failure() {
        let (mut script, session) = script().await;
        let pending = tokio::spawn({
            let session = Arc::clone(&session);
            async move { session.request(json!({ "command": "apps" })).await }
        });
        let _request = read_request(&mut script).await;
        write_response(&mut script, json!({"ok": true, "result": {}})).await;

        let response = pending.await.expect("the task joins").expect("a response");
        assert!(!response.ok);
    }

    #[tokio::test]
    async fn malformed_json_fails_the_waiting_request() {
        let (mut script, session) = script().await;
        let pending = tokio::spawn({
            let session = Arc::clone(&session);
            async move { session.request(json!({ "command": "apps" })).await }
        });
        let _request = read_request(&mut script).await;
        script
            .responses
            .write_all(b"{not json at all}\n")
            .await
            .expect("the response writes");

        let response = pending.await.expect("the task joins").expect("a response");
        assert!(!response.ok);
    }

    #[tokio::test]
    async fn the_end_of_the_output_fails_the_waiting_request() {
        let (mut script, session) = script().await;
        let pending = tokio::spawn({
            let session = Arc::clone(&session);
            async move { session.request(json!({ "command": "apps" })).await }
        });
        let _request = read_request(&mut script).await;
        drop(script.responses);

        let response = pending.await.expect("the task joins").expect("a response");
        assert!(!response.ok);
    }

    #[tokio::test]
    async fn an_oversized_request_is_refused_before_it_is_written() {
        let (mut script, session) = script().await;
        let payload = "x".repeat(MAX_HELPER_REQUEST_BYTES + 1024);
        let error = session
            .request(json!({ "command": "type", "text": payload }))
            .await
            .expect_err("an oversized request is refused");
        assert_eq!(error.code, AdapterErrorCode::InvalidArguments);

        // Nothing reached the helper.
        let mut line = String::new();
        let read = tokio::time::timeout(
            Duration::from_millis(200),
            script.requests.read_line(&mut line),
        )
        .await;
        assert!(read.is_err(), "the oversized request was not written");
    }

    #[tokio::test]
    async fn an_oversized_response_is_refused() {
        let payload = vec![b'x'; MAX_HELPER_RESPONSE_BYTES + 1];
        let mut reader = BufReader::new(std::io::Cursor::new(payload));
        let error = read_bounded_line(&mut reader, MAX_HELPER_RESPONSE_BYTES)
            .await
            .expect_err("an oversized response is refused");
        assert!(error.contains("byte limit"), "unexpected error: {error}");
    }

    #[tokio::test]
    async fn a_missing_helper_is_a_clean_failure() {
        let adapter = NdjsonComputerAdapter::new(
            "test",
            PathBuf::from("this-helper-does-not-exist-xeloxy.exe"),
        );
        let error = adapter
            .open(AdapterOpenRequest {
                computer_id: "computer-1".to_owned(),
                app: "notepad".to_owned(),
            })
            .await
            .expect_err("a missing helper cannot open");
        assert!(matches!(error.recovery, AdapterRecovery::Clean));
    }

    #[test]
    fn the_target_is_chosen_by_executable_name_or_title() {
        let apps = vec![
            AppInfo {
                target: WindowIdentity {
                    hwnd: "10".to_owned(),
                    pid: 20,
                    process_start_time: "30".to_owned(),
                },
                title: "Untitled - Notepad".to_owned(),
                executable_path: "C:\\Windows\\System32\\notepad.exe".to_owned(),
            },
            AppInfo {
                target: WindowIdentity {
                    hwnd: "40".to_owned(),
                    pid: 50,
                    process_start_time: "60".to_owned(),
                },
                title: "Calculator".to_owned(),
                executable_path: "C:\\Apps\\Calculator.exe".to_owned(),
            },
        ];
        let chosen = NdjsonComputerAdapter::choose_target(&apps, "notepad").expect("a match");
        assert_eq!(chosen.hwnd, "10");
        let chosen =
            NdjsonComputerAdapter::choose_target(&apps, "Calculator.exe").expect("a match");
        assert_eq!(chosen.hwnd, "40");
        assert!(NdjsonComputerAdapter::choose_target(&apps, "missing-app").is_none());
    }

    #[test]
    fn a_helper_error_keeps_its_replay_metadata() {
        let response = Response::failure(
            Some("7".to_owned()),
            xeloxy_computer::protocol::HelperError::new(
                ErrorCode::PersonInterrupted,
                "person input detected",
            )
            .with_detail("may_have_acted", true)
            .with_detail("actions_replayed", false),
        );
        let error = map_helper_error(&response);
        assert_eq!(error.code, AdapterErrorCode::PersonInterrupted);
        assert!(error.may_have_acted);
        assert!(!error.actions_replayed);
    }

    #[tokio::test]
    async fn a_real_helper_is_reaped_when_the_open_fails() {
        let Some(helper) = helper_binary() else {
            // The helper binary is built by its own package.  When it has
            // not been built yet there is nothing to exercise here.
            return;
        };
        let adapter = NdjsonComputerAdapter::new("test", helper);
        let error = adapter
            .open(AdapterOpenRequest {
                computer_id: "computer-1".to_owned(),
                app: "xeloxy-app-that-is-not-running".to_owned(),
            })
            .await
            .expect_err("no running window matches the requested app");
        assert!(
            matches!(error.recovery, AdapterRecovery::Clean),
            "the helper was not reaped: {:?}",
            error.recovery
        );
        assert_eq!(adapter.live_session_count().await, 0);
    }

    /// The helper binary, when the package has been built.
    fn helper_binary() -> Option<PathBuf> {
        let mut path = std::env::current_exe().ok()?;
        path.pop();
        if path.ends_with("deps") {
            path.pop();
        }
        let candidate = path.join("xeloxy-computer.exe");
        candidate.exists().then_some(candidate)
    }

    /// The helper must not be able to reach the bridge.
    ///
    /// The bearer value that lets the sidecar call the bridge is handed to
    /// the sidecar alone. If the helper inherited it, the helper could act
    /// on the desktop without the broker deciding who may do what, which is
    /// the one authority the broker exists to hold.
    #[test]
    fn the_helper_is_given_no_bridge_credential() {
        let mut command = helper_command(std::path::Path::new("xeloxy-computer.exe"));
        // `std::process::Command` reports an entry with no value as one
        // that is removed from the child's environment.
        let removals: Vec<String> = command
            .as_std_mut()
            .get_envs()
            .filter_map(|(name, value)| {
                value.is_none().then(|| name.to_string_lossy().into_owned())
            })
            .collect();
        assert!(
            removals
                .iter()
                .any(|name| name == crate::computer_bridge::BRIDGE_URL_ENV),
            "the bridge url was not removed: {removals:?}"
        );
        assert!(
            removals
                .iter()
                .any(|name| name == crate::computer_bridge::BRIDGE_TOKEN_ENV),
            "the bridge token was not removed: {removals:?}"
        );
    }
}
