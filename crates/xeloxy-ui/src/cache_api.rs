//! The local cache.
//!
//! The cache sits beside the profile rather than inside it, so it holds
//! derived data only: the window's own folder and anything that can be
//! rebuilt from the profile. A repair rebuilds what can be rebuilt, and a
//! reset clears the rest. Neither ever touches the profile, so the
//! person's own work is not at risk.
//!
//! The window's own folder is in use while the app is running, so a reset
//! schedules it for the next start rather than pulling it out from under
//! the window. The desktop shell reads the marker when it opens and clears
//! the folder then.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::RwLock;

use xeloxy_core::AppEvent;

use crate::state::SharedState;

/// The name of the marker that says the window's own cache is to be cleared
/// the next time the app starts.
pub const RESET_MARKER: &str = "cache-reset.pending";

/// The folder the window keeps its own data in.
const WINDOW_FOLDER: &str = "webview2";

/// How many steps a repair or a reset has.
const STEPS: usize = 2;

/// What a cache job is doing.
#[derive(Debug, Clone, Serialize)]
pub struct CacheJob {
    /// `repair` or `reset`.
    pub kind: String,
    /// `working`, `done`, `cancelled` or `failed`.
    pub phase: String,
    /// The step being done, in the person's words.
    pub step: String,
    /// How many steps are done, and how many there are.
    pub done: usize,
    pub total: usize,
    /// What happened, in the person's words.
    pub message: String,
    /// How many bytes were freed.
    pub freed_bytes: u64,
}

/// One thing in the cache.
#[derive(Debug, Clone, Serialize)]
pub struct CacheEntry {
    pub name: String,
    pub bytes: u64,
    /// `folder` or `file`.
    pub kind: String,
    /// Whether the running window is using it.
    pub in_use: bool,
}

/// The cache job that is running, and the flag that stops it.
#[derive(Default)]
pub struct CacheJobs {
    inner: RwLock<CacheJobsInner>,
}

#[derive(Default)]
struct CacheJobsInner {
    current: Option<CacheJob>,
    cancel: Option<Arc<AtomicBool>>,
}

impl CacheJobs {
    /// The job that is running, or the last one that ran.
    pub async fn current(&self) -> Option<CacheJob> {
        self.inner.read().await.current.clone()
    }

    /// Start a job. Returns nothing when one is already running.
    pub async fn start(&self, kind: &str) -> Option<Arc<AtomicBool>> {
        let mut inner = self.inner.write().await;
        if inner
            .current
            .as_ref()
            .is_some_and(|job| job.phase == "working")
        {
            return None;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        inner.current = Some(CacheJob {
            kind: kind.to_string(),
            phase: "working".to_string(),
            step: "Starting".to_string(),
            done: 0,
            total: STEPS,
            message: String::new(),
            freed_bytes: 0,
        });
        inner.cancel = Some(Arc::clone(&cancel));
        Some(cancel)
    }

    /// Record what the job is doing now.
    pub async fn progress(&self, step: &str, done: usize, message: &str) {
        let mut inner = self.inner.write().await;
        let Some(job) = inner.current.as_mut() else {
            return;
        };
        job.step = step.to_string();
        job.done = done;
        job.message = message.to_string();
    }

    /// Ask the running job to stop.
    ///
    /// The job checks the flag between its steps, so it stops at the next
    /// step rather than in the middle of one.
    pub async fn cancel(&self) -> bool {
        let inner = self.inner.read().await;
        match inner.cancel.as_ref() {
            Some(flag) => {
                flag.store(true, Ordering::SeqCst);
                true
            }
            None => false,
        }
    }

    /// Record how the job ended.
    pub async fn finish(&self, phase: &str, message: &str, freed_bytes: u64) {
        let mut inner = self.inner.write().await;
        let Some(job) = inner.current.as_mut() else {
            return;
        };
        job.phase = phase.to_string();
        job.step = match phase {
            "done" => "Finished",
            "cancelled" => "Stopped",
            _ => "Stopped",
        }
        .to_string();
        job.done = job.total;
        job.message = message.to_string();
        job.freed_bytes = freed_bytes;
        inner.cancel = None;
    }
}

/// The size of a file, or of a folder and everything in it.
///
/// A link is counted as nothing rather than followed, so a link that points
/// at its own folder cannot make this walk forever.
pub fn size_of(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    entries.flatten().map(|entry| size_of(&entry.path())).sum()
}

/// The things in the cache, largest first.
pub fn entries(cache: &Path) -> Vec<CacheEntry> {
    let Ok(dir) = std::fs::read_dir(cache) else {
        return Vec::new();
    };
    let mut found: Vec<CacheEntry> = dir
        .flatten()
        .map(|entry| {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            CacheEntry {
                bytes: size_of(&path),
                kind: if path.is_dir() {
                    "folder".to_string()
                } else {
                    "file".to_string()
                },
                in_use: name == WINDOW_FOLDER,
                name,
            }
        })
        .collect();
    found.sort_by(|a, b| b.bytes.cmp(&a.bytes).then(a.name.cmp(&b.name)));
    found
}

/// Whether the cache may be cleared.
///
/// The cache sits beside the profile, so it must never be the profile
/// itself and must never contain it. A profile that happens to sit inside
/// a folder called `cache` would otherwise lose its own work.
pub fn cache_is_separate(profile: &Path, cache: &Path) -> bool {
    if profile == cache {
        return false;
    }
    !profile.starts_with(cache)
}

/// Remove everything in the cache that is not the window's own folder.
///
/// The window's folder is in use while the app is running, so it is left
/// alone. A reset schedules it for the next start instead.
pub fn clear_derived(cache: &Path) -> u64 {
    let mut freed = 0;
    let Ok(dir) = std::fs::read_dir(cache) else {
        return 0;
    };
    for entry in dir.flatten() {
        let path = entry.path();
        if entry.file_name().to_string_lossy() == WINDOW_FOLDER {
            continue;
        }
        freed += size_of(&path);
        let _ = if path.is_dir() {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
    }
    freed
}

/// The cache: where it is, how big it is and what is in it.
pub async fn status(State(state): State<SharedState>) -> Json<Value> {
    let profile = state.paths.root().to_path_buf();
    let cache = state.paths.cache_dir();
    let index = state.memory.index_status();
    let job = state.cache_jobs.current().await;
    Json(json!({
        "ok": true,
        "path": cache,
        "bytes": size_of(&cache),
        "entries": entries(&cache),
        "separate": cache_is_separate(&profile, &cache),
        "memory_index": index,
        "job": job,
    }))
}

/// Repair the cache.
pub async fn repair_cache(State(state): State<SharedState>) -> Response {
    start_job(state, "repair").await
}

/// Reset the cache.
pub async fn reset_cache(State(state): State<SharedState>) -> Response {
    start_job(state, "reset").await
}

/// Stop the cache job that is running.
pub async fn cancel(State(state): State<SharedState>) -> Response {
    if state.cache_jobs.cancel().await {
        (
            StatusCode::OK,
            Json(json!({ "ok": true, "message": "The job is stopping." })),
        )
            .into_response()
    } else {
        (
            StatusCode::CONFLICT,
            Json(json!({ "ok": false, "error": "There is no cache job to stop." })),
        )
            .into_response()
    }
}

/// Start a cache job in the background.
///
/// The job runs on its own so the interface can show what it is doing and
/// can stop it. The flag is checked between the steps, so a stop takes
/// effect at the next step rather than in the middle of one.
async fn start_job(state: SharedState, kind: &str) -> Response {
    let Some(cancel) = state.cache_jobs.start(kind).await else {
        return (
            StatusCode::CONFLICT,
            Json(json!({ "ok": false, "error": "A cache job is already running." })),
        )
            .into_response();
    };
    let worker = Arc::clone(&state);
    let kind = kind.to_string();
    let kind_for_job = kind.clone();
    tokio::spawn(async move {
        let outcome = if kind_for_job == "repair" {
            repair(&worker, &cancel).await
        } else {
            reset(&worker, &cancel).await
        };
        match outcome {
            Outcome::Done { message, freed } => {
                worker.cache_jobs.finish("done", &message, freed).await;
            }
            Outcome::Cancelled => {
                worker
                    .cache_jobs
                    .finish("cancelled", "The job was stopped.", 0)
                    .await;
            }
            Outcome::Failed(message) => {
                worker.cache_jobs.finish("failed", &message, 0).await;
            }
        }
        announce(&worker).await;
    });
    (
        StatusCode::ACCEPTED,
        Json(json!({ "ok": true, "kind": kind })),
    )
        .into_response()
}

/// How a job ended.
enum Outcome {
    Done { message: String, freed: u64 },
    Cancelled,
    Failed(String),
}

/// Tell the interface what the job is doing now.
///
/// The progress is published as it happens, so the repair surface shows the
/// step rather than a button that waits.
async fn announce(state: &SharedState) {
    let Some(job) = state.cache_jobs.current().await else {
        return;
    };
    state.bus.publish(AppEvent::CacheJob {
        kind: job.kind,
        phase: job.phase,
        step: job.step,
        done: job.done,
        total: job.total,
        message: job.message,
        freed_bytes: job.freed_bytes,
    });
}

/// Repair the cache.
///
/// The memory index is rebuilt from the wiki, and everything in the cache
/// that is not the window's own folder is removed. The window's folder is
/// left alone, because the running window is using it.
async fn repair(state: &SharedState, cancel: &AtomicBool) -> Outcome {
    if cancel.load(Ordering::SeqCst) {
        return Outcome::Cancelled;
    }
    state
        .cache_jobs
        .progress(
            "Rebuilding the memory index",
            0,
            "The index is rebuilt from the wiki.",
        )
        .await;
    announce(state).await;
    let indexed = match state.memory.reindex() {
        Ok(index) => index.len(),
        Err(err) => {
            return Outcome::Failed(format!("The memory index could not be rebuilt: {err}"));
        }
    };
    state
        .cache_jobs
        .progress(
            "Rebuilding the memory index",
            1,
            &format!("The index holds {indexed} page(s)."),
        )
        .await;
    announce(state).await;
    if cancel.load(Ordering::SeqCst) {
        return Outcome::Cancelled;
    }
    state
        .cache_jobs
        .progress(
            "Clearing the derived cache",
            1,
            "The derived cache is removed.",
        )
        .await;
    announce(state).await;
    let freed = clear_derived(&state.paths.cache_dir());
    Outcome::Done {
        message: "The cache was repaired.".to_string(),
        freed,
    }
}

/// Reset the cache.
///
/// The derived cache is removed, and the window's own folder is scheduled
/// for the next start, because the running window is using it.
async fn reset(state: &SharedState, cancel: &AtomicBool) -> Outcome {
    if cancel.load(Ordering::SeqCst) {
        return Outcome::Cancelled;
    }
    state
        .cache_jobs
        .progress(
            "Clearing the derived cache",
            0,
            "The derived cache is removed.",
        )
        .await;
    announce(state).await;
    let freed = clear_derived(&state.paths.cache_dir());
    if cancel.load(Ordering::SeqCst) {
        return Outcome::Cancelled;
    }
    state
        .cache_jobs
        .progress(
            "Scheduling the window cache for the next start",
            1,
            "The window's own cache is cleared when XELOXY starts again.",
        )
        .await;
    announce(state).await;
    let marker = state.paths.config_dir().join(RESET_MARKER);
    if let Err(err) = std::fs::write(
        &marker,
        "the window cache is cleared the next time XELOXY starts\n",
    ) {
        return Outcome::Failed(format!("The reset could not be scheduled: {err}"));
    }
    Outcome::Done {
        message:
            "The cache was reset. The window's own cache is cleared the next time XELOXY starts."
                .to_string(),
        freed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_dir(name: &str) -> PathBuf {
        let base =
            std::env::temp_dir().join(format!("xeloxy-cache-{name}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&base).expect("a folder");
        base
    }

    #[test]
    fn the_size_of_a_file_is_its_length() {
        let dir = temp_dir("size");
        let file = dir.join("a.txt");
        std::fs::write(&file, b"hello").expect("a file");
        assert_eq!(size_of(&file), 5);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_size_of_a_folder_adds_up_what_is_in_it() {
        let dir = temp_dir("folder");
        std::fs::write(dir.join("a.txt"), b"hello").expect("a file");
        std::fs::create_dir_all(dir.join("inner")).expect("a folder");
        std::fs::write(dir.join("inner").join("b.txt"), b"hi").expect("a file");
        assert_eq!(size_of(&dir), 7);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_thing_has_no_size() {
        let dir = temp_dir("missing");
        assert_eq!(size_of(&dir.join("nothing")), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_cache_is_separate_from_the_profile() {
        let profile = PathBuf::from("E:\\XELOXY-Rust\\profile");
        let cache = PathBuf::from("E:\\XELOXY-Rust\\cache");
        assert!(cache_is_separate(&profile, &cache));
    }

    #[test]
    fn a_cache_that_is_the_profile_is_refused() {
        let profile = PathBuf::from("E:\\XELOXY-Rust\\cache");
        assert!(!cache_is_separate(&profile, &profile));
    }

    #[test]
    fn a_cache_that_holds_the_profile_is_refused() {
        let profile = PathBuf::from("E:\\XELOXY-Rust\\cache\\profile");
        let cache = PathBuf::from("E:\\XELOXY-Rust\\cache");
        assert!(!cache_is_separate(&profile, &cache));
    }

    #[test]
    fn the_window_folder_is_left_alone_when_the_cache_is_cleared() {
        let dir = temp_dir("clear");
        std::fs::create_dir_all(dir.join(WINDOW_FOLDER)).expect("a folder");
        std::fs::write(dir.join(WINDOW_FOLDER).join("keep.txt"), b"keep").expect("a file");
        std::fs::write(dir.join("derived.bin"), b"gone").expect("a file");
        let freed = clear_derived(&dir);
        assert_eq!(freed, 4);
        assert!(dir.join(WINDOW_FOLDER).join("keep.txt").is_file());
        assert!(!dir.join("derived.bin").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_entries_are_listed_with_the_window_folder_marked_as_in_use() {
        let dir = temp_dir("entries");
        std::fs::create_dir_all(dir.join(WINDOW_FOLDER)).expect("a folder");
        std::fs::write(dir.join("derived.bin"), b"1234").expect("a file");
        let found = entries(&dir);
        assert_eq!(found.len(), 2);
        let window = found
            .iter()
            .find(|item| item.name == WINDOW_FOLDER)
            .expect("it");
        assert!(window.in_use);
        let derived = found
            .iter()
            .find(|item| item.name == "derived.bin")
            .expect("it");
        assert!(!derived.in_use);
        assert_eq!(derived.bytes, 4);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_job_cannot_start_while_another_is_running() {
        let jobs = CacheJobs::default();
        let first = jobs.start("repair").await;
        assert!(first.is_some());
        assert!(jobs.start("reset").await.is_none());
        jobs.finish("done", "finished", 0).await;
        assert!(jobs.start("reset").await.is_some());
    }

    #[tokio::test]
    async fn a_finished_job_is_kept_as_the_last_one_that_ran() {
        let jobs = CacheJobs::default();
        jobs.start("repair").await;
        jobs.finish("done", "The cache was repaired.", 12).await;
        let job = jobs.current().await.expect("a job");
        assert_eq!(job.phase, "done");
        assert_eq!(job.freed_bytes, 12);
        assert_eq!(job.done, job.total);
    }

    #[tokio::test]
    async fn a_running_job_can_be_stopped() {
        let jobs = CacheJobs::default();
        let cancel = jobs.start("repair").await.expect("a job");
        assert!(jobs.cancel().await);
        assert!(cancel.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn there_is_nothing_to_stop_when_no_job_is_running() {
        let jobs = CacheJobs::default();
        assert!(!jobs.cancel().await);
    }
}
