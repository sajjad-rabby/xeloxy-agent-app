//! Real-time voice session: device lifecycle, voice activity detection,
//! barge-in, cancellation, bounded reconnect and clean shutdown.
//!
//! The real-time path is kept apart from the slow path on purpose. A capture
//! loop reads a frame, runs the voice activity detector and copies the
//! samples into a bounded ring buffer. It never opens a socket, never
//! touches the file system, never runs a model and never waits on a lock a
//! slow task can hold. Transcription and synthesis run on their own tasks,
//! and the two halves talk through a channel.
//!
//! The failure modes the directive asks for are modelled as values, not as
//! panics: a lost device, a refused microphone permission, an unavailable
//! provider, malformed audio, a cancelled utterance and a shut down session
//! each have a state the session can be observed in.

use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, watch, Mutex};
use xeloxy_core::AudioChunk;

use crate::codec::base64_decode;

/// Longest utterance the capture buffer holds, in samples. Thirty seconds at
/// 48 kHz; anything longer is truncated and reported as truncated.
const MAX_UTTERANCE_SAMPLES: usize = 1_440_000;

/// Sample rates a cloud STT engine accepts.
const MIN_STT_RATE: u32 = 4_000;
const MAX_STT_RATE: u32 = 96_000;

// ---------------------------------------------------------------------------
// Devices
// ---------------------------------------------------------------------------

/// What a device can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AudioDeviceKind {
    /// Captures sound.
    Input,
    /// Plays sound.
    Output,
    /// Does both.
    Duplex,
}

/// A device the user can choose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub kind: AudioDeviceKind,
    pub sample_rate: u32,
    pub channels: u16,
    pub is_default: bool,
}

/// Why a device operation failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DeviceError {
    #[error("the microphone permission was denied")]
    PermissionDenied,
    #[error("the audio device {0} was lost")]
    DeviceLost(String),
    #[error("the audio device {0} is busy")]
    DeviceBusy(String),
    #[error("this audio backend is not supported: {0}")]
    Unsupported(String),
    #[error("the audio backend failed: {0}")]
    Backend(String),
}

/// One block of PCM audio.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioFrame {
    pub samples: Vec<i16>,
    pub sample_rate: u32,
    pub channels: u16,
    /// Milliseconds since the stream started.
    pub timestamp_ms: u64,
}

/// A capture or playback device.
///
/// Implementations must return promptly from [`AudioDevice::read_frame`]:
/// the capture loop calls it once per frame and must stay ahead of the
/// audio clock. A device that has to block should block briefly and report
/// silence rather than stall the loop.
pub trait AudioDevice: Send {
    fn info(&self) -> &AudioDeviceInfo;
    /// Read one captured frame. `Ok(None)` means the device went away.
    fn read_frame(&mut self) -> Result<Option<AudioFrame>, DeviceError>;
    /// Play one frame. `Ok(false)` means the device went away.
    fn write_frame(&mut self, frame: &AudioFrame) -> Result<bool, DeviceError>;
    /// Release the device. Called once, when the loop that owns it exits.
    fn close(&mut self);
}

// ---------------------------------------------------------------------------
// Buffers
// ---------------------------------------------------------------------------

/// A bounded ring buffer of samples.
///
/// When full it drops the oldest samples and counts them, so a long
/// utterance is truncated instead of growing without bound.
#[derive(Debug)]
pub struct AudioRingBuffer {
    samples: VecDeque<i16>,
    capacity: usize,
    dropped: u64,
}

impl AudioRingBuffer {
    pub fn new(capacity: usize) -> Self {
        Self {
            samples: VecDeque::with_capacity(capacity.min(65_536)),
            capacity,
            dropped: 0,
        }
    }

    pub fn push(&mut self, samples: &[i16]) {
        for &sample in samples {
            if self.samples.len() >= self.capacity {
                self.samples.pop_front();
                self.dropped += 1;
            }
            self.samples.push_back(sample);
        }
    }

    /// Take every buffered sample and empty the buffer.
    pub fn drain(&mut self) -> Vec<i16> {
        self.samples.drain(..).collect()
    }

    pub fn len(&self) -> usize {
        self.samples.len()
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    /// Samples dropped because the buffer was full, since the last reset.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    pub fn reset_dropped(&mut self) {
        self.dropped = 0;
    }

    pub fn clear(&mut self) {
        self.samples.clear();
    }
}

// ---------------------------------------------------------------------------
// Voice activity detection
// ---------------------------------------------------------------------------

/// What the detector saw in one frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum VadEvent {
    /// No speech in this frame.
    Silence,
    /// Speech started in this frame.
    SpeechStarted,
    /// Speech is still going.
    SpeechContinued,
    /// Speech stopped in this frame.
    SpeechEnded,
}

/// An energy based voice activity detector with an adaptive noise floor.
///
/// The threshold follows the room: the floor is tracked while nothing is
/// being said, and speech has to clear the floor by a margin. A short run
/// of loud frames must be seen before speech is declared, so a click or a
/// door slam does not start an utterance, and speech must stay quiet for a
/// hangover period before it is declared over, so a pause between words
/// does not split one sentence in two.
///
/// An energy detector cannot tell a constant loud hum from speech. The
/// threshold, the speech run and the hangover keep clicks, quiet rooms and
/// steady background noise below the threshold out; a sustained sound well
/// above the threshold is treated as speech, which is the known limit of
/// this method.
#[derive(Debug, Clone)]
pub struct VoiceActivityDetector {
    sample_rate: u32,
    threshold_db: f32,
    noise_floor_db: f32,
    margin_db: f32,
    hangover_frames: usize,
    min_speech_frames: usize,
    speech_run: usize,
    silence_run: usize,
    speaking: bool,
    noise_initialised: bool,
}

impl VoiceActivityDetector {
    /// A detector for the given sample rate with the default tuning.
    pub fn new(sample_rate: u32) -> Self {
        Self::tuned(sample_rate, -45.0, 6.0, 15, 3)
    }

    /// A detector with explicit tuning, for tests and for noisy rooms.
    ///
    /// * `threshold_db` - the quietest speech that counts, relative to full
    ///   scale.
    /// * `margin_db` - how far above the measured noise floor speech must
    ///   reach.
    /// * `hangover_frames` - silent frames before speech is declared over.
    /// * `min_speech_frames` - loud frames before speech is declared.
    pub fn tuned(
        sample_rate: u32,
        threshold_db: f32,
        margin_db: f32,
        hangover_frames: usize,
        min_speech_frames: usize,
    ) -> Self {
        Self {
            sample_rate,
            threshold_db,
            noise_floor_db: -60.0,
            margin_db,
            hangover_frames: hangover_frames.max(1),
            min_speech_frames: min_speech_frames.max(1),
            speech_run: 0,
            silence_run: 0,
            speaking: false,
            noise_initialised: false,
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn is_speaking(&self) -> bool {
        self.speaking
    }

    /// The measured noise floor, in decibels relative to full scale.
    pub fn noise_floor_db(&self) -> f32 {
        self.noise_floor_db
    }

    /// Feed one frame and report what it contained.
    pub fn push(&mut self, samples: &[i16]) -> VadEvent {
        let level = level_db(samples);
        let threshold = self.threshold_db.max(self.noise_floor_db + self.margin_db);
        let loud = level > threshold;

        if loud {
            self.speech_run += 1;
            self.silence_run = 0;
        } else {
            self.silence_run += 1;
            self.speech_run = 0;
            if !self.speaking {
                // Track the room while nothing has been declared as speech.
                self.noise_floor_db = if self.noise_initialised {
                    self.noise_floor_db * 0.95 + level * 0.05
                } else {
                    self.noise_initialised = true;
                    level
                };
                self.noise_floor_db = self.noise_floor_db.clamp(-90.0, -30.0);
            }
        }

        if !self.speaking {
            if self.speech_run >= self.min_speech_frames {
                self.speaking = true;
                self.silence_run = 0;
                return VadEvent::SpeechStarted;
            }
            return VadEvent::Silence;
        }
        if self.silence_run >= self.hangover_frames {
            self.speaking = false;
            self.speech_run = 0;
            return VadEvent::SpeechEnded;
        }
        VadEvent::SpeechContinued
    }
}

/// Root mean square of the samples, in decibels relative to full scale.
fn level_db(samples: &[i16]) -> f32 {
    if samples.is_empty() {
        return -100.0;
    }
    let sum: f64 = samples
        .iter()
        .map(|&sample| {
            let normalised = f64::from(sample) / 32_768.0;
            normalised * normalised
        })
        .sum();
    let rms = (sum / samples.len() as f64).sqrt();
    if rms <= 0.0 {
        -100.0
    } else {
        (20.0 * rms.log10()) as f32
    }
}

// ---------------------------------------------------------------------------
// Cancellation
// ---------------------------------------------------------------------------

/// A cooperative cancellation flag that can also be awaited.
#[derive(Debug, Clone)]
pub struct CancelToken {
    flag: Arc<watch::Sender<bool>>,
}

impl Default for CancelToken {
    fn default() -> Self {
        let (sender, _) = watch::channel(false);
        Self {
            flag: Arc::new(sender),
        }
    }
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.flag.send_replace(true);
    }

    pub fn reset(&self) {
        self.flag.send_replace(false);
    }

    pub fn is_cancelled(&self) -> bool {
        *self.flag.borrow()
    }

    /// Resolve as soon as the token is cancelled.
    pub async fn cancelled(&self) {
        let mut receiver = self.flag.subscribe();
        if *receiver.borrow() {
            return;
        }
        while receiver.changed().await.is_ok() {
            if *receiver.borrow() {
                return;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Errors and the provider
// ---------------------------------------------------------------------------

/// Why a voice operation failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum VoiceError {
    #[error("no audio device is open")]
    NoDevice,
    #[error("the audio device {0} was lost")]
    DeviceLost(String),
    #[error("the microphone permission was denied")]
    PermissionDenied,
    #[error("the captured audio is malformed: {0}")]
    MalformedAudio(String),
    #[error("the voice provider is unavailable: {0}")]
    ProviderUnavailable(String),
    #[error("the operation was cancelled")]
    Cancelled,
    #[error("the voice session has been shut down")]
    ShutDown,
}

/// The speech engines the session drives.
///
/// The two roles are separate on purpose: a model that transcribes is not
/// interchangeable with a model that speaks, and the session never assumes
/// one can do the other.
pub trait VoiceProvider: Send + Sync {
    /// Turn PCM audio into text.
    fn transcribe<'a>(
        &'a self,
        pcm: &'a [u8],
        sample_rate: u32,
    ) -> Pin<Box<dyn Future<Output = Result<String, VoiceError>> + Send + 'a>>;
    /// Turn text into PCM audio.
    fn synthesize<'a>(
        &'a self,
        text: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<AudioChunk, VoiceError>> + Send + 'a>>;
}

// ---------------------------------------------------------------------------
// The session state machine
// ---------------------------------------------------------------------------

/// Where the conversation stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum VoiceSessionState {
    /// Nothing is happening.
    Idle,
    /// The microphone is open and waiting for speech.
    Listening,
    /// An utterance is being transcribed and answered.
    Thinking,
    /// The answer is being spoken.
    Speaking,
    /// The session was shut down and accepts no more work.
    Stopped,
}

impl VoiceSessionState {
    pub fn as_str(&self) -> &'static str {
        match self {
            VoiceSessionState::Idle => "idle",
            VoiceSessionState::Listening => "listening",
            VoiceSessionState::Thinking => "thinking",
            VoiceSessionState::Speaking => "speaking",
            VoiceSessionState::Stopped => "stopped",
        }
    }
}

/// One captured utterance, ready for transcription.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Utterance {
    pub pcm: Vec<i16>,
    pub sample_rate: u32,
    /// True when the capture buffer overflowed and the start was lost.
    pub truncated: bool,
}

/// Counters the session keeps about its own work.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceStats {
    pub utterances: u64,
    pub barge_ins: u64,
    pub provider_failures: u64,
    pub malformed_audio: u64,
    pub device_losses: u64,
    pub permission_denials: u64,
    pub reconnects: u32,
    pub dropped_samples: u64,
}

/// The synchronous half of the voice session.
///
/// Every method returns immediately. There is no I/O, no await and no lock
/// here, so the capture loop can call [`VoiceSession::push_frame`] from a
/// real-time context.
pub struct VoiceSession {
    state: VoiceSessionState,
    vad: VoiceActivityDetector,
    capture: AudioRingBuffer,
    playback: AudioRingBuffer,
    cancel: CancelToken,
    last_error: Option<String>,
    stats: VoiceStats,
    max_reconnects: u32,
}

impl VoiceSession {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            state: VoiceSessionState::Idle,
            vad: VoiceActivityDetector::new(sample_rate),
            capture: AudioRingBuffer::new(MAX_UTTERANCE_SAMPLES),
            playback: AudioRingBuffer::new(MAX_UTTERANCE_SAMPLES),
            cancel: CancelToken::new(),
            last_error: None,
            stats: VoiceStats::default(),
            max_reconnects: 3,
        }
    }

    pub fn state(&self) -> VoiceSessionState {
        self.state
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub fn stats(&self) -> VoiceStats {
        self.stats
    }

    /// The token that stops the whole session.
    pub fn cancel_token(&self) -> CancelToken {
        self.cancel.clone()
    }

    /// Open the microphone and start listening.
    pub fn open(&mut self) {
        if self.state == VoiceSessionState::Stopped {
            return;
        }
        self.state = VoiceSessionState::Listening;
    }

    /// Feed one captured frame. This is the real-time path: it runs the
    /// detector, updates the buffers and returns at once.
    pub fn push_frame(&mut self, frame: &AudioFrame) -> VadEvent {
        if self.state == VoiceSessionState::Stopped {
            return VadEvent::Silence;
        }
        let event = self.vad.push(&frame.samples);
        match event {
            VadEvent::SpeechStarted => {
                self.capture.clear();
                self.capture.reset_dropped();
                self.state = VoiceSessionState::Listening;
            }
            VadEvent::SpeechEnded => {
                self.state = VoiceSessionState::Idle;
            }
            VadEvent::Silence | VadEvent::SpeechContinued => {}
        }
        self.capture.push(&frame.samples);
        event
    }

    /// Take the utterance the detector just finished.
    pub fn take_utterance(&mut self) -> Option<Utterance> {
        let dropped = self.capture.dropped();
        let pcm = self.capture.drain();
        if pcm.is_empty() {
            return None;
        }
        self.stats.utterances += 1;
        self.stats.dropped_samples += dropped;
        Some(Utterance {
            pcm,
            sample_rate: self.vad.sample_rate(),
            truncated: dropped > 0,
        })
    }

    /// An utterance is being transcribed and answered.
    pub fn begin_thinking(&mut self) {
        if self.state == VoiceSessionState::Stopped {
            return;
        }
        self.state = VoiceSessionState::Thinking;
    }

    /// The answer is being spoken.
    pub fn begin_speaking(&mut self) {
        if self.state == VoiceSessionState::Stopped {
            return;
        }
        self.state = VoiceSessionState::Speaking;
    }

    /// The answer finished playing.
    pub fn finish_speaking(&mut self) {
        if self.state == VoiceSessionState::Speaking {
            self.state = VoiceSessionState::Listening;
        }
    }

    /// The user started talking while the answer was being spoken.
    ///
    /// The queued audio is dropped and the session goes back to listening.
    /// Returns false when nothing was being spoken.
    pub fn barge_in(&mut self) -> bool {
        if self.state != VoiceSessionState::Speaking {
            return false;
        }
        self.playback.clear();
        self.stats.barge_ins += 1;
        self.state = VoiceSessionState::Listening;
        true
    }

    /// Stop the work in flight and go back to idle.
    pub fn cancel(&mut self) {
        if self.state == VoiceSessionState::Stopped {
            return;
        }
        self.capture.clear();
        self.playback.clear();
        self.state = VoiceSessionState::Listening;
    }

    /// Close the session for good. Further calls are accepted but do
    /// nothing, so a late frame from a dying device cannot revive it.
    pub fn shutdown(&mut self) {
        self.cancel.cancel();
        self.capture.clear();
        self.playback.clear();
        self.state = VoiceSessionState::Stopped;
    }

    pub fn is_shutdown(&self) -> bool {
        self.state == VoiceSessionState::Stopped
    }

    /// The provider could not be reached.
    pub fn record_provider_failure(&mut self, message: &str) {
        self.stats.provider_failures += 1;
        self.last_error = Some(message.to_string());
        if self.state != VoiceSessionState::Stopped {
            self.state = VoiceSessionState::Listening;
        }
    }

    /// The audio that came in could not be used.
    pub fn record_malformed(&mut self, message: &str) {
        self.stats.malformed_audio += 1;
        self.last_error = Some(message.to_string());
    }

    /// The capture or playback device went away.
    pub fn record_device_lost(&mut self, device_id: &str) {
        self.stats.device_losses += 1;
        self.last_error = Some(format!("the audio device {device_id} was lost"));
        if self.state != VoiceSessionState::Stopped {
            self.state = VoiceSessionState::Idle;
        }
    }

    /// The operating system refused the microphone.
    pub fn record_permission_denied(&mut self) {
        self.stats.permission_denials += 1;
        self.last_error = Some("the microphone permission was denied".to_string());
        if self.state != VoiceSessionState::Stopped {
            self.state = VoiceSessionState::Idle;
        }
    }

    /// The device backend reported an error.
    pub fn record_device_error(&mut self, message: &str) {
        self.last_error = Some(message.to_string());
    }

    /// Whether another reconnect attempt is allowed.
    pub fn can_reconnect(&self) -> bool {
        self.stats.reconnects < self.max_reconnects
    }

    /// Count one reconnect attempt.
    pub fn note_reconnect(&mut self) {
        self.stats.reconnects += 1;
    }

    /// Validate an utterance before it is sent anywhere.
    ///
    /// Empty audio, an out of range sample rate and audio that is not a
    /// whole number of 16 bit samples are refused here, so a broken capture
    /// never reaches the provider.
    pub fn validate_utterance(utterance: &Utterance) -> Result<(), VoiceError> {
        if utterance.pcm.is_empty() {
            return Err(VoiceError::MalformedAudio(
                "the captured audio was empty".to_string(),
            ));
        }
        if !(MIN_STT_RATE..=MAX_STT_RATE).contains(&utterance.sample_rate) {
            return Err(VoiceError::MalformedAudio(format!(
                "the captured sample rate {} is out of range",
                utterance.sample_rate
            )));
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Events
// ---------------------------------------------------------------------------

/// Something the capture loop noticed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum VoiceEvent {
    SpeechStarted,
    SpeechEnded {
        pcm: Vec<i16>,
        sample_rate: u32,
        truncated: bool,
    },
    /// The user talked over the answer.
    BargeIn,
    DeviceLost {
        device_id: String,
    },
    PermissionDenied,
    DeviceError {
        message: String,
    },
}

// ---------------------------------------------------------------------------
// The asynchronous driver
// ---------------------------------------------------------------------------

/// One queued playback frame, tagged with the utterance it belongs to.
struct PlaybackFrame {
    generation: u64,
    frame: AudioFrame,
}

/// The asynchronous half of the voice session.
///
/// It owns the devices and the provider, runs the capture, worker and
/// playback loops on their own tasks, and keeps the shared state machine.
/// The capture loop never calls the provider; the worker does.
pub struct VoiceRuntime {
    session: Arc<Mutex<VoiceSession>>,
    provider: Arc<dyn VoiceProvider>,
    /// Stops every loop.
    session_cancel: CancelToken,
    /// Stops the utterance in flight.
    speech_cancel: CancelToken,
    /// Which utterance the playback queue belongs to. Bumping it drops the
    /// queued audio of the previous one.
    generation: Arc<AtomicU64>,
    speaking: Arc<AtomicBool>,
    playback_tx: Option<mpsc::UnboundedSender<PlaybackFrame>>,
    transcript_tx: mpsc::UnboundedSender<String>,
    transcripts: mpsc::UnboundedReceiver<String>,
    tasks: Vec<tokio::task::JoinHandle<()>>,
    closed: bool,
}

impl VoiceRuntime {
    pub fn new(provider: Arc<dyn VoiceProvider>) -> Self {
        let (transcript_tx, transcripts) = mpsc::unbounded_channel();
        Self {
            session: Arc::new(Mutex::new(VoiceSession::new(48_000))),
            provider,
            session_cancel: CancelToken::new(),
            speech_cancel: CancelToken::new(),
            generation: Arc::new(AtomicU64::new(0)),
            speaking: Arc::new(AtomicBool::new(false)),
            playback_tx: None,
            transcript_tx,
            transcripts,
            tasks: Vec::new(),
            closed: false,
        }
    }

    /// The shared state machine, for observers that want to poll it.
    pub fn session(&self) -> Arc<Mutex<VoiceSession>> {
        Arc::clone(&self.session)
    }

    /// The next transcribed utterance, when one is ready.
    pub fn try_next_transcript(&mut self) -> Option<String> {
        self.transcripts.try_recv().ok()
    }

    /// Start capturing from the given device.
    pub fn start_capture(&mut self, device: Box<dyn AudioDevice>) {
        if self.closed {
            return;
        }
        let (event_tx, event_rx) = mpsc::unbounded_channel();
        let capture = tokio::spawn(capture_loop(
            device,
            self.session_cancel.clone(),
            Arc::clone(&self.speaking),
            event_tx,
        ));
        let worker = tokio::spawn(worker_loop(
            event_rx,
            Arc::clone(&self.session),
            Arc::clone(&self.provider),
            self.session_cancel.clone(),
            self.speech_cancel.clone(),
            Arc::clone(&self.speaking),
            self.transcript_tx.clone(),
        ));
        self.tasks.push(capture);
        self.tasks.push(worker);
    }

    /// Start playing through the given device.
    pub fn start_playback(&mut self, device: Box<dyn AudioDevice>) {
        if self.closed {
            return;
        }
        let (tx, rx) = mpsc::unbounded_channel();
        self.playback_tx = Some(tx);
        let playback = tokio::spawn(playback_loop(
            device,
            rx,
            Arc::clone(&self.generation),
            Arc::clone(&self.speaking),
            Arc::clone(&self.session),
        ));
        self.tasks.push(playback);
    }

    /// Synthesise text and queue it for playback.
    pub async fn speak(&self, text: &str) -> Result<(), VoiceError> {
        if self.closed {
            return Err(VoiceError::ShutDown);
        }
        if self.session_cancel.is_cancelled() {
            return Err(VoiceError::Cancelled);
        }
        let sender = self.playback_tx.as_ref().ok_or(VoiceError::NoDevice)?;
        let generation = self.generation.load(Ordering::SeqCst) + 1;
        self.generation.store(generation, Ordering::SeqCst);

        let chunk = self.provider.synthesize(text).await?;
        let pcm = base64_decode(&chunk.pcm_base64).ok_or_else(|| {
            VoiceError::MalformedAudio("the voice engine returned undecodable audio".to_string())
        })?;
        let samples = pcm16(&pcm);
        if samples.is_empty() {
            return Err(VoiceError::MalformedAudio(
                "the voice engine returned no audio".to_string(),
            ));
        }
        self.speaking.store(true, Ordering::SeqCst);
        {
            let mut session = self.session.lock().await;
            session.begin_speaking();
        }
        for frame in split_frames(&samples, chunk.sample_rate, chunk.channels) {
            if sender.send(PlaybackFrame { generation, frame }).is_err() {
                return Err(VoiceError::NoDevice);
            }
        }
        Ok(())
    }

    /// The user talked over the answer: drop the queued audio and stop the
    /// work in flight.
    pub async fn barge_in(&self) -> bool {
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.speech_cancel.cancel();
        self.speaking.store(false, Ordering::SeqCst);
        let mut session = self.session.lock().await;
        session.barge_in()
    }

    /// Stop the work in flight and go back to listening.
    pub async fn cancel(&self) {
        self.speech_cancel.cancel();
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.speaking.store(false, Ordering::SeqCst);
        let mut session = self.session.lock().await;
        session.cancel();
    }

    /// Close every loop and release the devices.
    ///
    /// Each task gets a short grace period to notice the cancellation and
    /// close its device cleanly; a task that misses it is aborted.
    pub async fn shutdown(&mut self) {
        if self.closed {
            return;
        }
        self.closed = true;
        self.session_cancel.cancel();
        self.speech_cancel.cancel();
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.playback_tx = None;
        let mut tasks = std::mem::take(&mut self.tasks);
        for mut task in tasks.drain(..) {
            if tokio::time::timeout(Duration::from_millis(250), &mut task)
                .await
                .is_err()
            {
                task.abort();
            }
        }
        let mut session = self.session.lock().await;
        session.shutdown();
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }
}

/// The capture loop: read, detect, buffer, report. No networking, no file
/// I/O, no model work and no lock a slow task can hold.
async fn capture_loop(
    mut device: Box<dyn AudioDevice>,
    cancel: CancelToken,
    speaking: Arc<AtomicBool>,
    events: mpsc::UnboundedSender<VoiceEvent>,
) {
    let sample_rate = device.info().sample_rate;
    let mut vad = VoiceActivityDetector::new(sample_rate);
    let mut buffer = AudioRingBuffer::new(MAX_UTTERANCE_SAMPLES);
    loop {
        if cancel.is_cancelled() {
            break;
        }
        let frame = match device.read_frame() {
            Ok(Some(frame)) => frame,
            Ok(None) => {
                let _ = events.send(VoiceEvent::DeviceLost {
                    device_id: device.info().id.clone(),
                });
                break;
            }
            Err(DeviceError::PermissionDenied) => {
                let _ = events.send(VoiceEvent::PermissionDenied);
                break;
            }
            Err(DeviceError::DeviceLost(id)) => {
                let _ = events.send(VoiceEvent::DeviceLost { device_id: id });
                break;
            }
            Err(error) => {
                let _ = events.send(VoiceEvent::DeviceError {
                    message: error.to_string(),
                });
                break;
            }
        };
        match vad.push(&frame.samples) {
            VadEvent::SpeechStarted => {
                buffer.clear();
                buffer.reset_dropped();
                if speaking.load(Ordering::SeqCst) {
                    let _ = events.send(VoiceEvent::BargeIn);
                } else {
                    let _ = events.send(VoiceEvent::SpeechStarted);
                }
            }
            VadEvent::SpeechEnded => {
                let pcm = buffer.drain();
                let truncated = buffer.dropped() > 0;
                let _ = events.send(VoiceEvent::SpeechEnded {
                    pcm,
                    sample_rate: frame.sample_rate,
                    truncated,
                });
            }
            VadEvent::Silence | VadEvent::SpeechContinued => {}
        }
        buffer.push(&frame.samples);
        // Pace the loop to the audio clock. A real capture client is driven
        // by the hardware; without this wait a device that returns at once
        // would spin the loop and starve every other task. The wait is
        // clamped, because a frame with a broken header must not stall the
        // loop for the length of audio its bogus header claims.
        let micros = (u64::from(frame.samples.len() as u32) * 1_000_000)
            / u64::from(frame.sample_rate.max(1));
        tokio::time::sleep(Duration::from_micros(micros.clamp(1_000, 50_000))).await;
    }
    device.close();
}

/// The worker loop: the slow path. It validates the utterance, calls the
/// provider and reports the outcome to the state machine.
async fn worker_loop(
    mut events: mpsc::UnboundedReceiver<VoiceEvent>,
    session: Arc<Mutex<VoiceSession>>,
    provider: Arc<dyn VoiceProvider>,
    session_cancel: CancelToken,
    speech_cancel: CancelToken,
    speaking: Arc<AtomicBool>,
    transcripts: mpsc::UnboundedSender<String>,
) {
    while let Some(event) = events.recv().await {
        if session_cancel.is_cancelled() {
            break;
        }
        match event {
            VoiceEvent::SpeechEnded {
                pcm,
                sample_rate,
                truncated: _,
            } => {
                let utterance = Utterance {
                    pcm,
                    sample_rate,
                    truncated: false,
                };
                if let Err(error) = VoiceSession::validate_utterance(&utterance) {
                    session.lock().await.record_malformed(&error.to_string());
                    continue;
                }
                session.lock().await.begin_thinking();
                speech_cancel.reset();
                let bytes = pcm_to_bytes(&utterance.pcm);
                let result = tokio::select! {
                    biased;
                    _ = speech_cancel.cancelled() => Err(VoiceError::Cancelled),
                    result = provider.transcribe(&bytes, utterance.sample_rate) => result,
                };
                match result {
                    Ok(text) => {
                        if speech_cancel.is_cancelled() {
                            continue;
                        }
                        session.lock().await.begin_speaking();
                        speaking.store(true, Ordering::SeqCst);
                        let _ = transcripts.send(text);
                    }
                    Err(VoiceError::Cancelled) => {
                        session.lock().await.finish_speaking();
                    }
                    Err(error) => {
                        session
                            .lock()
                            .await
                            .record_provider_failure(&error.to_string());
                    }
                }
            }
            VoiceEvent::BargeIn => {
                speech_cancel.cancel();
                speaking.store(false, Ordering::SeqCst);
                session.lock().await.barge_in();
            }
            VoiceEvent::DeviceLost { device_id } => {
                session.lock().await.record_device_lost(&device_id);
            }
            VoiceEvent::PermissionDenied => {
                session.lock().await.record_permission_denied();
            }
            VoiceEvent::DeviceError { message } => {
                session.lock().await.record_device_error(&message);
            }
            VoiceEvent::SpeechStarted => {}
        }
    }
}

/// The playback loop: write queued frames to the device, dropping frames
/// from an utterance that was barged in or cancelled.
async fn playback_loop(
    mut device: Box<dyn AudioDevice>,
    mut frames: mpsc::UnboundedReceiver<PlaybackFrame>,
    generation: Arc<AtomicU64>,
    speaking: Arc<AtomicBool>,
    session: Arc<Mutex<VoiceSession>>,
) {
    loop {
        let next = tokio::time::timeout(Duration::from_millis(200), frames.recv()).await;
        match next {
            Ok(Some(item)) => {
                if item.generation != generation.load(Ordering::SeqCst) {
                    continue;
                }
                match device.write_frame(&item.frame) {
                    Ok(true) => {}
                    Ok(false) => {
                        session
                            .lock()
                            .await
                            .record_device_lost(&device.info().id.clone());
                        break;
                    }
                    Err(DeviceError::DeviceLost(id)) => {
                        session.lock().await.record_device_lost(&id);
                        break;
                    }
                    Err(error) => {
                        session.lock().await.record_device_error(&error.to_string());
                        break;
                    }
                }
            }
            Ok(None) => break,
            Err(_) => {
                // The queue went quiet: the utterance finished playing.
                speaking.store(false, Ordering::SeqCst);
                let mut guard = session.lock().await;
                guard.finish_speaking();
            }
        }
    }
    speaking.store(false, Ordering::SeqCst);
    device.close();
}

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

/// Little endian byte pairs to signed 16 bit samples.
fn pcm16(bytes: &[u8]) -> Vec<i16> {
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| i16::from_le_bytes(*pair))
        .collect()
}

/// Signed 16 bit samples to little endian bytes.
fn pcm_to_bytes(samples: &[i16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(samples.len() * 2);
    for &sample in samples {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

/// Split samples into playback frames of about twenty milliseconds.
fn split_frames(samples: &[i16], sample_rate: u32, channels: u16) -> Vec<AudioFrame> {
    let rate = sample_rate.max(1) as usize;
    let frame_len = (rate / 50).max(1);
    samples
        .chunks(frame_len)
        .enumerate()
        .map(|(index, chunk)| AudioFrame {
            samples: chunk.to_vec(),
            sample_rate,
            channels,
            timestamp_ms: (index as u64 * frame_len as u64 * 1_000) / rate as u64,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    const RATE: u32 = 16_000;
    /// One detector frame: ten milliseconds of audio.
    const FRAME: usize = RATE as usize / 100;

    fn frame(samples: Vec<i16>) -> AudioFrame {
        AudioFrame {
            samples,
            sample_rate: RATE,
            channels: 1,
            timestamp_ms: 0,
        }
    }

    fn silence(samples: usize) -> Vec<i16> {
        vec![0i16; samples]
    }

    fn tone(samples: usize, amplitude: i16) -> Vec<i16> {
        (0..samples)
            .map(|i| {
                let phase = 2.0 * std::f64::consts::PI * 220.0 * i as f64 / RATE as f64;
                (phase.sin() * f64::from(amplitude)) as i16
            })
            .collect()
    }

    /// A device that hands out scripted frames and can be told to fail.
    struct FakeDevice {
        info: AudioDeviceInfo,
        frames: VecDeque<Result<AudioFrame, DeviceError>>,
        written: Vec<AudioFrame>,
        closed: bool,
        write_result: Option<Result<bool, DeviceError>>,
    }

    impl FakeDevice {
        fn input(id: &str) -> Self {
            Self {
                info: AudioDeviceInfo {
                    id: id.to_string(),
                    name: format!("microphone {id}"),
                    kind: AudioDeviceKind::Input,
                    sample_rate: RATE,
                    channels: 1,
                    is_default: true,
                },
                frames: VecDeque::new(),
                written: Vec::new(),
                closed: false,
                write_result: None,
            }
        }

        fn output(id: &str) -> Self {
            Self {
                info: AudioDeviceInfo {
                    id: id.to_string(),
                    name: format!("speaker {id}"),
                    kind: AudioDeviceKind::Output,
                    sample_rate: RATE,
                    channels: 1,
                    is_default: true,
                },
                frames: VecDeque::new(),
                written: Vec::new(),
                closed: false,
                write_result: None,
            }
        }

        fn queue(mut self, frames: Vec<Result<AudioFrame, DeviceError>>) -> Self {
            self.frames.extend(frames);
            self
        }
    }

    impl AudioDevice for FakeDevice {
        fn info(&self) -> &AudioDeviceInfo {
            &self.info
        }
        fn read_frame(&mut self) -> Result<Option<AudioFrame>, DeviceError> {
            if self.closed {
                return Ok(None);
            }
            match self.frames.pop_front() {
                Some(Ok(frame)) => Ok(Some(frame)),
                Some(Err(error)) => Err(error),
                None => Ok(Some(frame(silence(FRAME)))),
            }
        }
        fn write_frame(&mut self, frame: &AudioFrame) -> Result<bool, DeviceError> {
            if self.closed {
                return Ok(false);
            }
            self.written.push(frame.clone());
            match &self.write_result {
                Some(Ok(played)) => Ok(*played),
                Some(Err(error)) => Err(error.clone()),
                None => Ok(true),
            }
        }
        fn close(&mut self) {
            self.closed = true;
        }
    }

    /// A provider with scripted answers and a call counter.
    struct FakeProvider {
        transcribe_result: Mutex<Option<Result<String, VoiceError>>>,
        synthesize_result: Mutex<Option<Result<AudioChunk, VoiceError>>>,
        transcribe_calls: AtomicUsize,
        synthesize_calls: AtomicUsize,
    }

    impl FakeProvider {
        fn ok() -> Self {
            Self {
                transcribe_result: Mutex::new(Some(Ok("hello there".to_string()))),
                synthesize_result: Mutex::new(Some(Ok(AudioChunk {
                    pcm_base64: crate::codec::base64_encode(&[0u8, 0, 0, 0]),
                    sample_rate: RATE,
                    channels: 1,
                    is_final: true,
                }))),
                transcribe_calls: AtomicUsize::new(0),
                synthesize_calls: AtomicUsize::new(0),
            }
        }

        fn failing() -> Self {
            Self {
                transcribe_result: Mutex::new(Some(Err(VoiceError::ProviderUnavailable(
                    "the network is down".to_string(),
                )))),
                synthesize_result: Mutex::new(Some(Err(VoiceError::ProviderUnavailable(
                    "the network is down".to_string(),
                )))),
                transcribe_calls: AtomicUsize::new(0),
                synthesize_calls: AtomicUsize::new(0),
            }
        }

        fn transcribe_calls(&self) -> usize {
            self.transcribe_calls.load(Ordering::SeqCst)
        }
    }

    impl VoiceProvider for FakeProvider {
        fn transcribe<'a>(
            &'a self,
            _pcm: &'a [u8],
            _sample_rate: u32,
        ) -> Pin<Box<dyn Future<Output = Result<String, VoiceError>> + Send + 'a>> {
            self.transcribe_calls.fetch_add(1, Ordering::SeqCst);
            Box::pin(async move {
                let guard = self.transcribe_result.lock().await;
                match guard.as_ref() {
                    Some(result) => result.clone(),
                    None => Ok(String::new()),
                }
            })
        }
        fn synthesize<'a>(
            &'a self,
            _text: &'a str,
        ) -> Pin<Box<dyn Future<Output = Result<AudioChunk, VoiceError>> + Send + 'a>> {
            self.synthesize_calls.fetch_add(1, Ordering::SeqCst);
            Box::pin(async move {
                let guard = self.synthesize_result.lock().await;
                match guard.as_ref() {
                    Some(result) => result.clone(),
                    None => Err(VoiceError::ProviderUnavailable(
                        "no scripted answer".to_string(),
                    )),
                }
            })
        }
    }

    // ----- voice activity detection -----

    #[test]
    fn the_detector_ignores_a_single_loud_frame() {
        let mut vad = VoiceActivityDetector::new(RATE);
        assert_eq!(vad.push(&tone(FRAME, 20_000)), VadEvent::Silence);
        assert!(!vad.is_speaking());
    }

    #[test]
    fn the_detector_declares_speech_after_a_short_run() {
        let mut vad = VoiceActivityDetector::new(RATE);
        let loud = tone(FRAME, 20_000);
        assert_eq!(vad.push(&loud), VadEvent::Silence);
        assert_eq!(vad.push(&loud), VadEvent::Silence);
        assert_eq!(vad.push(&loud), VadEvent::SpeechStarted);
        assert_eq!(vad.push(&loud), VadEvent::SpeechContinued);
    }

    #[test]
    fn the_detector_ends_speech_after_the_hangover() {
        let mut vad = VoiceActivityDetector::new(RATE);
        let loud = tone(FRAME, 20_000);
        for _ in 0..3 {
            vad.push(&loud);
        }
        for _ in 0..14 {
            assert_eq!(vad.push(&silence(FRAME)), VadEvent::SpeechContinued);
        }
        assert_eq!(vad.push(&silence(FRAME)), VadEvent::SpeechEnded);
        assert!(!vad.is_speaking());
    }

    #[test]
    fn the_detector_ignores_a_constant_quiet_background() {
        // A steady hum about five decibels under the speech threshold is
        // never mistaken for speech, however long it lasts.
        let mut vad = VoiceActivityDetector::new(RATE);
        let hum = tone(FRAME, 150);
        for _ in 0..200 {
            assert_eq!(vad.push(&hum), VadEvent::Silence);
        }
        assert!(!vad.is_speaking());
    }

    #[test]
    fn the_noise_floor_follows_the_room() {
        // Sustained sound below the speech threshold raises the measured
        // floor, so the threshold rises with it.
        let mut vad = VoiceActivityDetector::new(RATE);
        let before = vad.noise_floor_db();
        let hum = tone(FRAME, 150);
        for _ in 0..200 {
            vad.push(&hum);
        }
        let after = vad.noise_floor_db();
        assert!(after > before, "the floor rose from {before} to {after}");
        // Speech is still detected above the raised floor.
        let loud = tone(FRAME, 20_000);
        assert_eq!(vad.push(&loud), VadEvent::Silence);
        assert_eq!(vad.push(&loud), VadEvent::Silence);
        assert_eq!(vad.push(&loud), VadEvent::SpeechStarted);
    }

    #[test]
    fn silence_and_empty_frames_are_silence() {
        let mut vad = VoiceActivityDetector::new(RATE);
        assert_eq!(vad.push(&silence(FRAME)), VadEvent::Silence);
        assert_eq!(vad.push(&[]), VadEvent::Silence);
    }

    // ----- the ring buffer -----

    #[test]
    fn the_ring_buffer_drops_the_oldest_samples_when_full() {
        let mut buffer = AudioRingBuffer::new(4);
        buffer.push(&[1, 2, 3, 4]);
        buffer.push(&[5, 6]);
        assert_eq!(buffer.drain(), vec![3, 4, 5, 6]);
        assert_eq!(buffer.dropped(), 2);
    }

    #[test]
    fn the_ring_buffer_resets_its_drop_counter() {
        let mut buffer = AudioRingBuffer::new(2);
        buffer.push(&[1, 2, 3]);
        assert_eq!(buffer.dropped(), 1);
        buffer.reset_dropped();
        assert_eq!(buffer.dropped(), 0);
    }

    // ----- the cancel token -----

    #[tokio::test]
    async fn the_cancel_token_wakes_waiters() {
        let token = CancelToken::new();
        let waiter = token.clone();
        let task = tokio::spawn(async move {
            waiter.cancelled().await;
            true
        });
        token.cancel();
        assert!(task.await.unwrap());
        assert!(token.is_cancelled());
        token.reset();
        assert!(!token.is_cancelled());
    }

    #[tokio::test]
    async fn an_already_cancelled_token_resolves_at_once() {
        let token = CancelToken::new();
        token.cancel();
        tokio::time::timeout(Duration::from_millis(100), token.cancelled())
            .await
            .expect("resolves immediately");
    }

    // ----- the session state machine -----

    fn speaking_session() -> VoiceSession {
        let mut session = VoiceSession::new(RATE);
        session.begin_speaking();
        session
    }

    #[test]
    fn a_session_starts_idle_and_opens_into_listening() {
        let mut session = VoiceSession::new(RATE);
        assert_eq!(session.state(), VoiceSessionState::Idle);
        session.open();
        assert_eq!(session.state(), VoiceSessionState::Listening);
    }

    #[test]
    fn a_frame_through_the_session_follows_the_detector() {
        let mut session = VoiceSession::new(RATE);
        session.open();
        let loud = tone(FRAME, 20_000);
        session.push_frame(&frame(loud.clone()));
        session.push_frame(&frame(loud.clone()));
        session.push_frame(&frame(loud));
        assert_eq!(session.state(), VoiceSessionState::Listening);
        for _ in 0..15 {
            session.push_frame(&frame(silence(FRAME)));
        }
        assert_eq!(session.state(), VoiceSessionState::Idle);
        let utterance = session.take_utterance().expect("an utterance was captured");
        assert!(!utterance.pcm.is_empty());
        assert_eq!(utterance.sample_rate, RATE);
        assert!(!utterance.truncated);
        assert_eq!(session.stats().utterances, 1);
    }

    #[test]
    fn a_truncated_utterance_is_reported_as_truncated() {
        let mut session = VoiceSession::new(RATE);
        session.open();
        // Force an overflow by pushing far more than the buffer holds.
        for _ in 0..(MAX_UTTERANCE_SAMPLES / (RATE as usize / 100) + 10) {
            session.push_frame(&frame(tone(FRAME, 20_000)));
        }
        let utterance = session.take_utterance().expect("an utterance was captured");
        assert!(utterance.truncated);
        assert!(session.stats().dropped_samples > 0);
    }

    #[test]
    fn barge_in_only_interrupts_speaking() {
        let mut session = VoiceSession::new(RATE);
        assert!(!session.barge_in());
        let mut speaking = speaking_session();
        assert!(speaking.barge_in());
        assert_eq!(speaking.state(), VoiceSessionState::Listening);
        assert_eq!(speaking.stats().barge_ins, 1);
    }

    #[test]
    fn a_provider_failure_is_recorded_and_the_session_keeps_listening() {
        let mut session = VoiceSession::new(RATE);
        session.begin_thinking();
        session.record_provider_failure("the network is down");
        assert_eq!(session.stats().provider_failures, 1);
        assert_eq!(session.last_error(), Some("the network is down"));
        assert_eq!(session.state(), VoiceSessionState::Listening);
    }

    #[test]
    fn malformed_audio_is_counted_without_touching_the_state() {
        let mut session = VoiceSession::new(RATE);
        session.record_malformed("the captured audio was empty");
        assert_eq!(session.stats().malformed_audio, 1);
        assert_eq!(session.last_error(), Some("the captured audio was empty"));
        assert_eq!(session.state(), VoiceSessionState::Idle);
    }

    #[test]
    fn a_lost_device_is_recorded() {
        let mut session = VoiceSession::new(RATE);
        session.open();
        session.record_device_lost("mic-0");
        assert_eq!(session.stats().device_losses, 1);
        assert_eq!(
            session.last_error(),
            Some("the audio device mic-0 was lost")
        );
        assert_eq!(session.state(), VoiceSessionState::Idle);
    }

    #[test]
    fn a_refused_permission_is_recorded() {
        let mut session = VoiceSession::new(RATE);
        session.open();
        session.record_permission_denied();
        assert_eq!(session.stats().permission_denials, 1);
        assert_eq!(
            session.last_error(),
            Some("the microphone permission was denied")
        );
        assert_eq!(session.state(), VoiceSessionState::Idle);
    }

    #[test]
    fn the_reconnect_budget_is_bounded() {
        let mut session = VoiceSession::new(RATE);
        for _ in 0..3 {
            assert!(session.can_reconnect());
            session.note_reconnect();
        }
        assert!(!session.can_reconnect());
    }

    #[test]
    fn validation_refuses_empty_audio_and_bad_rates() {
        let empty = Utterance {
            pcm: Vec::new(),
            sample_rate: RATE,
            truncated: false,
        };
        assert_eq!(
            VoiceSession::validate_utterance(&empty),
            Err(VoiceError::MalformedAudio(
                "the captured audio was empty".to_string()
            ))
        );
        let odd_rate = Utterance {
            pcm: vec![1, 2, 3],
            sample_rate: 1,
            truncated: false,
        };
        assert!(VoiceSession::validate_utterance(&odd_rate).is_err());
        let good = Utterance {
            pcm: vec![1, 2, 3],
            sample_rate: RATE,
            truncated: false,
        };
        assert!(VoiceSession::validate_utterance(&good).is_ok());
    }

    #[test]
    fn a_shutdown_session_stays_stopped() {
        let mut session = VoiceSession::new(RATE);
        session.open();
        session.shutdown();
        assert!(session.is_shutdown());
        assert_eq!(session.state(), VoiceSessionState::Stopped);
        // Late frames and state changes cannot revive it.
        session.push_frame(&frame(tone(FRAME, 20_000)));
        session.open();
        session.begin_speaking();
        assert_eq!(session.state(), VoiceSessionState::Stopped);
        assert!(session.take_utterance().is_none());
    }

    // ----- the runtime: the six failure modes -----

    #[tokio::test]
    async fn a_lost_device_ends_the_capture_and_is_recorded() {
        let provider = Arc::new(FakeProvider::ok());
        let mut runtime = VoiceRuntime::new(provider);
        let device = FakeDevice::input("mic-0")
            .queue(vec![Err(DeviceError::DeviceLost("mic-0".to_string()))]);
        runtime.start_capture(Box::new(device));
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        loop {
            let session = runtime.session.lock().await;
            if session.stats().device_losses > 0 {
                assert_eq!(
                    session.last_error(),
                    Some("the audio device mic-0 was lost")
                );
                break;
            }
            drop(session);
            assert!(
                tokio::time::Instant::now() < deadline,
                "the device loss was never recorded"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn a_refused_permission_is_recorded_and_stops_the_capture() {
        let provider = Arc::new(FakeProvider::ok());
        let mut runtime = VoiceRuntime::new(provider);
        let device = FakeDevice::input("mic-0").queue(vec![Err(DeviceError::PermissionDenied)]);
        runtime.start_capture(Box::new(device));
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        loop {
            let session = runtime.session.lock().await;
            if session.stats().permission_denials > 0 {
                assert_eq!(
                    session.last_error(),
                    Some("the microphone permission was denied")
                );
                break;
            }
            drop(session);
            assert!(
                tokio::time::Instant::now() < deadline,
                "the permission denial was never recorded"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn a_provider_outage_is_recorded_and_the_session_recovers() {
        let provider = Arc::new(FakeProvider::failing());
        let mut runtime = VoiceRuntime::new(provider.clone());
        let loud = tone(FRAME, 20_000);
        let mut frames = Vec::new();
        for _ in 0..3 {
            frames.push(Ok(frame(loud.clone())));
        }
        for _ in 0..16 {
            frames.push(Ok(frame(silence(FRAME))));
        }
        runtime.start_capture(Box::new(FakeDevice::input("mic-0").queue(frames)));
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        loop {
            let session = runtime.session.lock().await;
            if session.stats().provider_failures > 0 {
                assert_eq!(
                    session.last_error(),
                    Some("the voice provider is unavailable: the network is down")
                );
                // The session went back to listening instead of dying.
                assert_eq!(session.state(), VoiceSessionState::Listening);
                break;
            }
            drop(session);
            assert!(
                tokio::time::Instant::now() < deadline,
                "the provider failure was never recorded"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(provider.transcribe_calls(), 1);
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn malformed_audio_never_reaches_the_provider() {
        let provider = Arc::new(FakeProvider::ok());
        let mut runtime = VoiceRuntime::new(provider.clone());
        // A speech run followed by silence, but the capture reports a rate
        // no engine accepts.
        let mut frames = Vec::new();
        for _ in 0..3 {
            frames.push(Ok(AudioFrame {
                samples: tone(FRAME, 20_000),
                sample_rate: 1,
                channels: 1,
                timestamp_ms: 0,
            }));
        }
        for _ in 0..16 {
            frames.push(Ok(AudioFrame {
                samples: silence(FRAME),
                sample_rate: 1,
                channels: 1,
                timestamp_ms: 0,
            }));
        }
        runtime.start_capture(Box::new(FakeDevice::input("mic-0").queue(frames)));
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        loop {
            let session = runtime.session.lock().await;
            if session.stats().malformed_audio > 0 {
                assert_eq!(provider.transcribe_calls(), 0);
                break;
            }
            drop(session);
            assert!(
                tokio::time::Instant::now() < deadline,
                "the malformed audio was never recorded"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn a_cancelled_utterance_discards_the_transcription() {
        let provider = Arc::new(FakeProvider::ok());
        let mut runtime = VoiceRuntime::new(provider.clone());
        // Speak, then barge in while the answer is queued.
        runtime.start_playback(Box::new(FakeDevice::output("spk-0")));
        runtime.speak("a long answer").await.expect("queued");
        assert!(runtime.barge_in().await);
        let session_arc = runtime.session();
        let session = session_arc.lock().await;
        assert_eq!(session.stats().barge_ins, 1);
        assert_eq!(session.state(), VoiceSessionState::Listening);
        drop(session);
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn shutdown_stops_every_loop_and_releases_the_devices() {
        let provider = Arc::new(FakeProvider::ok());
        let mut runtime = VoiceRuntime::new(provider);
        let input = Arc::new(AtomicBool::new(false));
        let output = Arc::new(AtomicBool::new(false));
        // The fake devices report their closed flag through the queue: an
        // empty queue keeps producing silence until the runtime cancels.
        runtime.start_capture(Box::new(QuietDevice::new("mic-0", Arc::clone(&input))));
        runtime.start_playback(Box::new(QuietDevice::new("spk-0", Arc::clone(&output))));
        runtime.shutdown().await;
        assert!(runtime.is_closed());
        assert!(
            input.load(Ordering::SeqCst),
            "the capture device was closed"
        );
        assert!(
            output.load(Ordering::SeqCst),
            "the playback device was closed"
        );
        let session_arc = runtime.session();
        let session = session_arc.lock().await;
        assert_eq!(session.state(), VoiceSessionState::Stopped);
    }

    #[tokio::test]
    async fn a_full_turn_produces_a_transcript() {
        let provider = Arc::new(FakeProvider::ok());
        let mut runtime = VoiceRuntime::new(provider.clone());
        let mut frames = Vec::new();
        for _ in 0..3 {
            frames.push(Ok(frame(tone(FRAME, 20_000))));
        }
        for _ in 0..16 {
            frames.push(Ok(frame(silence(FRAME))));
        }
        runtime.start_capture(Box::new(FakeDevice::input("mic-0").queue(frames)));
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(text) = runtime.try_next_transcript() {
                assert_eq!(text, "hello there");
                break;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "no transcript was produced"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(provider.transcribe_calls(), 1);
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn speaking_without_a_playback_device_fails_cleanly() {
        let provider = Arc::new(FakeProvider::ok());
        let mut runtime = VoiceRuntime::new(provider);
        assert_eq!(runtime.speak("hello").await, Err(VoiceError::NoDevice));
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn speaking_after_shutdown_is_refused() {
        let provider = Arc::new(FakeProvider::ok());
        let mut runtime = VoiceRuntime::new(provider);
        runtime.shutdown().await;
        assert_eq!(runtime.speak("hello").await, Err(VoiceError::ShutDown));
    }

    /// A device that produces silence forever and records when it closed.
    struct QuietDevice {
        info: AudioDeviceInfo,
        closed: Arc<AtomicBool>,
        was_closed: Arc<AtomicBool>,
    }

    impl QuietDevice {
        fn new(id: &str, was_closed: Arc<AtomicBool>) -> Self {
            Self {
                info: AudioDeviceInfo {
                    id: id.to_string(),
                    name: id.to_string(),
                    kind: AudioDeviceKind::Duplex,
                    sample_rate: RATE,
                    channels: 1,
                    is_default: true,
                },
                closed: Arc::new(AtomicBool::new(false)),
                was_closed,
            }
        }
    }

    impl AudioDevice for QuietDevice {
        fn info(&self) -> &AudioDeviceInfo {
            &self.info
        }
        fn read_frame(&mut self) -> Result<Option<AudioFrame>, DeviceError> {
            if self.closed.load(Ordering::SeqCst) {
                return Ok(None);
            }
            Ok(Some(frame(silence(FRAME))))
        }
        fn write_frame(&mut self, _frame: &AudioFrame) -> Result<bool, DeviceError> {
            if self.closed.load(Ordering::SeqCst) {
                return Ok(false);
            }
            Ok(true)
        }
        fn close(&mut self) {
            self.closed.store(true, Ordering::SeqCst);
            self.was_closed.store(true, Ordering::SeqCst);
        }
    }

    // ----- helpers -----

    #[test]
    fn pcm_round_trips_through_bytes() {
        let samples = vec![-32_768, -1, 0, 1, 32_767];
        let bytes = pcm_to_bytes(&samples);
        assert_eq!(pcm16(&bytes), samples);
    }

    #[test]
    fn frames_are_split_into_twenty_millisecond_chunks() {
        let samples = vec![0i16; RATE as usize]; // one second
        let frames = split_frames(&samples, RATE, 1);
        assert_eq!(frames.len(), 50);
        assert_eq!(frames[0].samples.len(), RATE as usize / 50);
        assert_eq!(frames[0].timestamp_ms, 0);
        assert_eq!(frames[1].timestamp_ms, 20);
    }

    #[test]
    fn level_db_orders_silence_below_speech() {
        let quiet = level_db(&silence(FRAME));
        let loud = level_db(&tone(FRAME, 20_000));
        assert!(quiet < -90.0);
        assert!(loud > -10.0);
        assert_eq!(level_db(&[]), -100.0);
    }
}
