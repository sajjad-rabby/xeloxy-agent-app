//! The automations: tasks that run on a schedule.
//!
//! An automation is a prompt, a workspace and a schedule. When the schedule
//! comes due, the prompt is sent to the engine as if the person had typed
//! it, and the answer lands in a conversation of its own.
//!
//! Everything is stored in the same embedded transactional database the task
//! store uses, so an automation survives a restart and a run is one atomic
//! write rather than two.
//!
//! The schedule is local wall time. "Every day at 09:00" means nine in the
//! morning where the person is, not nine in the morning in Greenwich, and it
//! stays nine in the morning when the clocks change.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::{DateTime, Datelike, Duration, Local, LocalResult, NaiveDateTime, TimeZone, Timelike};
use redb::{Database, ReadableTable, TableDefinition};
use serde::{Deserialize, Serialize};
use xeloxy_core::{Result, XeloxyError};

const AUTOMATIONS: TableDefinition<&str, &[u8]> = TableDefinition::new("automations");
const RUNS: TableDefinition<&str, &[u8]> = TableDefinition::new("automation_runs");

/// How many times a failing run is tried again before the automation is
/// switched off.
pub const DEFAULT_MAX_ATTEMPTS: u32 = 3;

/// How long the app waits before it tries a failed run again.
pub const RETRY_DELAY_MS: i64 = 5 * 60 * 1000;

/// The days of the week, as the schedule names them.
pub const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// When an automation runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Schedule {
    /// Every day at the same local time.
    Daily {
        /// The hour, 0 to 23.
        hour: u32,
        /// The minute, 0 to 59.
        minute: u32,
    },
    /// Every week on the same local day and time.
    Weekly {
        /// The day, 0 for Monday through 6 for Sunday.
        day: u8,
        /// The hour, 0 to 23.
        hour: u32,
        /// The minute, 0 to 59.
        minute: u32,
    },
    /// Every so many minutes, counted from the moment the automation was
    /// made.
    Interval {
        /// The number of minutes between runs. At least one.
        minutes: u32,
    },
    /// Once, at a fixed moment.
    Once {
        /// When it runs, in milliseconds since the Unix epoch.
        at: i64,
    },
}

impl Schedule {
    /// The next moment the schedule comes due after `now_ms`.
    ///
    /// `None` means the schedule has no future: a one-time schedule whose
    /// moment has passed never comes due again.
    pub fn next_after(&self, now_ms: i64) -> Option<i64> {
        match self {
            Schedule::Daily { hour, minute } => {
                next_local_time(now_ms + 1, *hour, *minute, |_| true)
            }
            Schedule::Weekly { day, hour, minute } => {
                next_local_time(now_ms + 1, *hour, *minute, |candidate| {
                    /* `weekday` counts from Monday as zero, which is the same
                    count the schedule uses. */
                    candidate.weekday().num_days_from_monday() as u8 == *day
                })
            }
            Schedule::Interval { minutes } => {
                let step = i64::from(*minutes.max(&1)) * 60 * 1000;
                Some(now_ms + step)
            }
            Schedule::Once { at } => (*at > now_ms).then_some(*at),
        }
    }

    /// The schedule as the interface shows it.
    pub fn describe(&self) -> String {
        match self {
            Schedule::Daily { hour, minute } => {
                format!("Every day at {:02}:{:02}", hour, minute)
            }
            Schedule::Weekly { day, hour, minute } => format!(
                "Every {} at {:02}:{:02}",
                WEEKDAYS.get(*day as usize).copied().unwrap_or("Mon"),
                hour,
                minute
            ),
            Schedule::Interval { minutes } => format!("Every {minutes} minutes"),
            Schedule::Once { at } => {
                let moment = Local.timestamp_millis_opt(*at).single();
                match moment {
                    Some(moment) => format!("Once at {}", moment.format("%H:%M")),
                    None => "Once".to_string(),
                }
            }
        }
    }
}

/// The next local time that matches, strictly after `now_ms`.
///
/// The clock is read in the local zone, so a daily schedule keeps its wall
/// time when the clocks change. The search walks forward a day at a time
/// until it finds a day that matches, which is at most seven steps.
fn next_local_time(
    now_ms: i64,
    hour: u32,
    minute: u32,
    matches: impl Fn(DateTime<Local>) -> bool,
) -> Option<i64> {
    next_local_time_in(&Local, now_ms, hour, minute, matches)
}

/// Resolve one wall time in a zone.
///
/// A wall time can name no instant at all (the spring-forward gap, when
/// 02:30 never happens) or two instants (the fall-back overlap, when
/// 01:30 happens twice). The overlap resolves to the earlier instant; the
/// gap resolves to `None` so the caller can move to the next candidate
/// day. Neither may abort the whole search: an automation that silently
/// never runs again after a clock change is the failure this prevents.
fn resolve_wall_time<Tz: TimeZone>(zone: &Tz, wall: NaiveDateTime) -> Option<DateTime<Tz>> {
    match wall.and_local_timezone(zone.clone()) {
        LocalResult::Single(moment) => Some(moment),
        LocalResult::Ambiguous(earlier, _later) => Some(earlier),
        LocalResult::None => None,
    }
}

/// [`next_local_time`] in an arbitrary zone, so the clock-change behaviour
/// is testable without depending on the machine's zone.
fn next_local_time_in<Tz: TimeZone>(
    zone: &Tz,
    now_ms: i64,
    hour: u32,
    minute: u32,
    matches: impl Fn(DateTime<Tz>) -> bool,
) -> Option<i64> {
    let now = zone.timestamp_millis_opt(now_ms).earliest()?;
    let hour = hour.min(23);
    let minute = minute.min(59);

    /* The candidate is built in the zone, so the wall time is the one the
    person asked for. Fifteen days covers a weekly schedule whose day
    this week falls in the spring-forward gap: asked for the day after
    its weekday, its next real slot is thirteen days on. */
    let mut day = now.date_naive();
    for _ in 0..15 {
        if let Some(candidate) = day
            .and_hms_opt(hour, minute, 0)
            .and_then(|wall| resolve_wall_time(zone, wall))
        {
            if candidate > now && matches(candidate.clone()) {
                return Some(candidate.timestamp_millis());
            }
        }
        // A gap day is skipped, never fatal.
        day = day.succ_opt()?;
    }
    None
}

/// How a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    /// The run is still working.
    Running,
    /// The run finished and the answer was made.
    Succeeded,
    /// The run could not finish.
    Failed,
    /// The run was due while the app was closed, so it was not made.
    Missed,
    /// The person stopped the run.
    Cancelled,
}

impl RunStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            RunStatus::Running => "Running",
            RunStatus::Succeeded => "Succeeded",
            RunStatus::Failed => "Failed",
            RunStatus::Missed => "Missed",
            RunStatus::Cancelled => "Cancelled",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Some(match value.trim().to_ascii_lowercase().as_str() {
            "running" => RunStatus::Running,
            "succeeded" => RunStatus::Succeeded,
            "failed" => RunStatus::Failed,
            "missed" => RunStatus::Missed,
            "cancelled" => RunStatus::Cancelled,
            _ => return None,
        })
    }
}

/// One automation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Automation {
    /// Stable id, e.g. `aut_...`.
    pub id: String,
    /// The name shown on the screen.
    pub name: String,
    /// What the automation asks for.
    pub prompt: String,
    /// The folder the run belongs to.
    pub workspace: String,
    /// When it runs.
    pub schedule: Schedule,
    /// Whether it runs at all.
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Whether a Windows notification is asked for when it finishes.
    ///
    /// The notification itself belongs to the reminders work. The flag is
    /// kept here so the choice is not lost when that work lands.
    #[serde(default)]
    pub notify: bool,
    /// When it was made.
    pub created_at: i64,
    /// When it was last touched.
    pub updated_at: i64,
    /// When it is next due, in milliseconds since the Unix epoch.
    #[serde(default)]
    pub next_run_at: Option<i64>,
    /// When a failed run is tried again, in milliseconds since the epoch.
    ///
    /// The retry is a separate moment from the schedule, so a failure does
    /// not move the regular slot. It is cleared when the run succeeds.
    #[serde(default)]
    pub retry_at: Option<i64>,
    /// When it last ran.
    #[serde(default)]
    pub last_run_at: Option<i64>,
    /// The conversation its runs belong to.
    #[serde(default)]
    pub conversation: Option<String>,
    /// How many times it has failed in a row.
    #[serde(default)]
    pub attempts: u32,
    /// How many times it may fail before it is switched off.
    #[serde(default = "default_max_attempts")]
    pub max_attempts: u32,
}

fn default_true() -> bool {
    true
}

fn default_max_attempts() -> u32 {
    DEFAULT_MAX_ATTEMPTS
}

impl Automation {
    /// A new automation, due for the first time after `now_ms`.
    pub fn new(
        name: String,
        prompt: String,
        workspace: String,
        schedule: Schedule,
        now_ms: i64,
    ) -> Self {
        let next_run_at = schedule.next_after(now_ms);
        Self {
            id: format!("aut_{}", uuid::Uuid::new_v4().simple()),
            name,
            prompt,
            workspace,
            schedule,
            enabled: true,
            notify: false,
            created_at: now_ms,
            updated_at: now_ms,
            next_run_at,
            retry_at: None,
            last_run_at: None,
            conversation: None,
            attempts: 0,
            max_attempts: DEFAULT_MAX_ATTEMPTS,
        }
    }

    /// Whether the automation is due at `now_ms`.
    pub fn is_due(&self, now_ms: i64) -> bool {
        self.enabled && self.next_run_at.is_some_and(|at| at <= now_ms)
    }
}

/// One run of an automation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutomationRun {
    /// Stable id, e.g. `run_...`.
    pub id: String,
    /// The automation the run belongs to.
    pub automation_id: String,
    /// When the run started.
    pub started_at: i64,
    /// When the run finished.
    #[serde(default)]
    pub finished_at: Option<i64>,
    /// How the run ended.
    pub status: RunStatus,
    /// The conversation the answer landed in.
    #[serde(default)]
    pub conversation: Option<String>,
    /// What the run said, when it said anything.
    #[serde(default)]
    pub reply: String,
    /// Why the run failed, when it did.
    #[serde(default)]
    pub detail: String,
}

impl AutomationRun {
    /// A run that has just started.
    pub fn start(automation_id: &str, now_ms: i64) -> Self {
        Self {
            id: format!("run_{}", uuid::Uuid::new_v4().simple()),
            automation_id: automation_id.to_string(),
            started_at: now_ms,
            finished_at: None,
            status: RunStatus::Running,
            conversation: None,
            reply: String::new(),
            detail: String::new(),
        }
    }
}

/// What the scheduler does with an automation whose time has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Due {
    /// The app was closed when the automation was due, so the run is
    /// recorded as missed rather than made.
    Missed,
    /// The run is to be made now.
    Run,
}

/// Whether an automation is due, and what to do about it.
///
/// `started_at_ms` is when the app was started. A run that was due before
/// that was missed: the app was closed, and a run that was due while the
/// app was shut is not made when the app comes back. The person is told it
/// was missed rather than finding a burst of runs they never asked for.
pub fn due_action(automation: &Automation, now_ms: i64, started_at_ms: i64) -> Option<Due> {
    if !automation.is_due(now_ms) {
        return None;
    }
    let at = automation.next_run_at.unwrap_or(now_ms);
    Some(if at < started_at_ms {
        Due::Missed
    } else {
        Due::Run
    })
}

/// What happens to an automation after a run succeeded.
///
/// The next time is the next moment the schedule comes due. A one-time
/// schedule has no next moment, so the automation is simply done.
pub fn after_success(automation: &mut Automation, now_ms: i64) {
    automation.attempts = 0;
    automation.next_run_at = automation.schedule.next_after(now_ms);
}

/// What happens to an automation after a run was missed.
///
/// The schedule moves on, the same way it does after a run. The attempt
/// counter is not touched: a run that was missed is not a failure of the
/// automation.
pub fn after_missed(automation: &mut Automation, now_ms: i64) {
    automation.next_run_at = automation.schedule.next_after(now_ms);
}

/// What happens to an automation after a run failed.
///
/// The run is tried again a few minutes later while the attempt budget
/// lasts. When the budget is spent the automation is switched off, so a
/// broken automation does not keep failing every day on its own. The
/// person turns it back on when the cause is fixed.
///
/// Returns whether the run will be tried again.
pub fn after_failure(automation: &mut Automation, now_ms: i64) -> bool {
    automation.attempts = automation.attempts.saturating_add(1);
    if automation.attempts < automation.max_attempts {
        automation.next_run_at = Some(now_ms + RETRY_DELAY_MS);
        true
    } else {
        automation.enabled = false;
        automation.next_run_at = None;
        automation.attempts = 0;
        false
    }
}

/// The durable automations.
#[derive(Clone)]
pub struct AutomationStore {
    db: Arc<Database>,
    path: PathBuf,
}

impl std::fmt::Debug for AutomationStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AutomationStore")
            .field("path", &self.path)
            .finish()
    }
}

impl AutomationStore {
    /// Open (or create) the automations at `path`.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| XeloxyError::Io {
                path: parent.to_path_buf(),
                source: e,
            })?;
        }
        let db = Database::create(&path).map_err(|e| {
            XeloxyError::Config(format!(
                "could not open the automations at {}: {e}",
                path.display()
            ))
        })?;

        let write = db.begin_write().map_err(db_error)?;
        {
            write.open_table(AUTOMATIONS).map_err(db_error)?;
            write.open_table(RUNS).map_err(db_error)?;
        }
        write.commit().map_err(db_error)?;

        Ok(Self {
            db: Arc::new(db),
            path,
        })
    }

    /// Where the automations live.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Every automation, by name.
    pub fn automations(&self) -> Result<Vec<Automation>> {
        let read = self.db.begin_read().map_err(db_error)?;
        let table = read.open_table(AUTOMATIONS).map_err(db_error)?;
        let mut automations = Vec::new();
        for entry in table.iter().map_err(db_error)? {
            let (_, value) = entry.map_err(db_error)?;
            let automation: Automation =
                serde_json::from_slice(value.value()).map_err(serde_error)?;
            automations.push(automation);
        }
        automations.sort_by_key(|automation| automation.name.to_lowercase());
        Ok(automations)
    }

    /// One automation.
    pub fn automation(&self, id: &str) -> Result<Option<Automation>> {
        let read = self.db.begin_read().map_err(db_error)?;
        let table = read.open_table(AUTOMATIONS).map_err(db_error)?;
        let Some(value) = table.get(id).map_err(db_error)? else {
            return Ok(None);
        };
        let automation: Automation = serde_json::from_slice(value.value()).map_err(serde_error)?;
        Ok(Some(automation))
    }

    /// Insert or replace an automation.
    pub fn put_automation(&self, automation: &Automation) -> Result<()> {
        let bytes = serde_json::to_vec(automation).map_err(serde_error)?;
        let write = self.db.begin_write().map_err(db_error)?;
        {
            write
                .open_table(AUTOMATIONS)
                .map_err(db_error)?
                .insert(automation.id.as_str(), bytes.as_slice())
                .map_err(db_error)?;
        }
        write.commit().map_err(db_error)
    }

    /// Remove an automation and every run it made.
    pub fn remove_automation(&self, id: &str) -> Result<bool> {
        let runs = self.runs(id)?;
        let write = self.db.begin_write().map_err(db_error)?;
        {
            write
                .open_table(AUTOMATIONS)
                .map_err(db_error)?
                .remove(id)
                .map_err(db_error)?;
            let mut table = write.open_table(RUNS).map_err(db_error)?;
            for run in runs {
                table
                    .remove(run_key(&run.automation_id, run.started_at, &run.id).as_str())
                    .map_err(db_error)?;
            }
        }
        write.commit().map_err(db_error)?;
        Ok(self.automation(id)?.is_none())
    }

    /// The runs of one automation, newest first.
    pub fn runs(&self, automation_id: &str) -> Result<Vec<AutomationRun>> {
        let read = self.db.begin_read().map_err(db_error)?;
        let table = read.open_table(RUNS).map_err(db_error)?;
        let mut runs = Vec::new();
        for entry in table.iter().map_err(db_error)? {
            let (key, value) = entry.map_err(db_error)?;
            if !key.value().starts_with(&format!("{automation_id}:")) {
                continue;
            }
            let run: AutomationRun = serde_json::from_slice(value.value()).map_err(serde_error)?;
            runs.push(run);
        }
        runs.sort_by_key(|run| std::cmp::Reverse(run.started_at));
        Ok(runs)
    }

    /// Insert or replace a run.
    pub fn put_run(&self, run: &AutomationRun) -> Result<()> {
        let bytes = serde_json::to_vec(run).map_err(serde_error)?;
        let key = run_key(&run.automation_id, run.started_at, &run.id);
        let write = self.db.begin_write().map_err(db_error)?;
        {
            write
                .open_table(RUNS)
                .map_err(db_error)?
                .insert(key.as_str(), bytes.as_slice())
                .map_err(db_error)?;
        }
        write.commit().map_err(db_error)
    }
}

/// The key a run is stored under.
///
/// The automation comes first, so the runs of one automation are found
/// together, and the start time comes next, so the runs come back in order.
fn run_key(automation_id: &str, started_at: i64, run_id: &str) -> String {
    format!("{automation_id}:{started_at:020}:{run_id}")
}

fn db_error<E: std::fmt::Display>(error: E) -> XeloxyError {
    XeloxyError::Config(format!("automation store error: {error}"))
}

fn serde_error(error: serde_json::Error) -> XeloxyError {
    XeloxyError::Json(error)
}

/// The local time of day a schedule names, as hours and minutes.
pub fn parse_time(value: &str) -> Option<(u32, u32)> {
    let (hour, minute) = value.trim().split_once(':')?;
    let hour = hour.trim().parse::<u32>().ok()?;
    let minute = minute.trim().parse::<u32>().ok()?;
    if hour > 23 || minute > 59 {
        return None;
    }
    Some((hour, minute))
}

/// The day a schedule names, as a number from Monday.
pub fn parse_day(value: &str) -> Option<u8> {
    WEEKDAYS
        .iter()
        .position(|day| day.eq_ignore_ascii_case(value.trim()))
        .map(|index| index as u8)
}

/// The moment a one-time schedule names, in milliseconds since the epoch.
///
/// The time is read in the local zone, so "once at 09:00" means nine in the
/// morning where the person is.
pub fn parse_once(value: &str, now_ms: i64) -> Option<i64> {
    parse_once_in(&Local, value, now_ms)
}

/// [`parse_once`] in an arbitrary zone, for the same reason as
/// [`next_local_time_in`].
fn parse_once_in<Tz: TimeZone>(zone: &Tz, value: &str, now_ms: i64) -> Option<i64> {
    let (hour, minute) = parse_time(value)?;
    let now = zone.timestamp_millis_opt(now_ms).earliest()?;
    /* A moment that has already passed today is taken to mean tomorrow, so
    a one-time schedule can be made for a time that is still to come. A
    moment inside the spring-forward gap does not exist that day, so it
    rolls to the next day the same way; a fall-back overlap resolves to
    the earlier instant. The walk is bounded: gaps are a day at most, so
    a few days always suffice. */
    let mut day = now.date_naive();
    for _ in 0..4 {
        if let Some(candidate) = day
            .and_hms_opt(hour, minute, 0)
            .and_then(|wall| resolve_wall_time(zone, wall))
        {
            if candidate > now {
                return Some(candidate.timestamp_millis());
            }
        }
        day = day.succ_opt()?;
    }
    None
}

/// The hour and minute of a moment, in the local zone.
pub fn local_time_parts(at_ms: i64) -> (u32, u32) {
    match Local.timestamp_millis_opt(at_ms).single() {
        Some(moment) => (moment.hour(), moment.minute()),
        None => (0, 0),
    }
}

/// The day of a moment, in the local zone, as a number from Monday.
pub fn local_day(at_ms: i64) -> u8 {
    match Local.timestamp_millis_opt(at_ms).single() {
        Some(moment) => moment.weekday().num_days_from_monday() as u8,
        None => 0,
    }
}

/// How far a moment is from now, in whole minutes, for the interface.
pub fn minutes_from_now(now_ms: i64, at_ms: i64) -> i64 {
    Duration::milliseconds(at_ms - now_ms).num_minutes()
}

/// A moment as the run history shows it, in the local zone.
pub fn format_moment(at_ms: i64) -> String {
    match Local.timestamp_millis_opt(at_ms).single() {
        Some(moment) => moment.format("%Y-%m-%d %H:%M").to_string(),
        None => "unknown".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, AutomationStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = AutomationStore::open(dir.path().join("automations.redb")).unwrap();
        (dir, store)
    }

    /// A moment in the local zone, so the tests do not depend on the zone
    /// the machine happens to be in.
    fn local(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> i64 {
        Local
            .with_ymd_and_hms(year, month, day, hour, minute, 0)
            .single()
            .expect("the moment exists")
            .timestamp_millis()
    }

    #[test]
    fn a_daily_schedule_comes_due_the_next_day() {
        let now = local(2026, 11, 21, 8, 0);
        let schedule = Schedule::Daily { hour: 9, minute: 0 };
        let next = schedule.next_after(now).expect("it comes due");
        assert_eq!(next, local(2026, 11, 21, 9, 0));
    }

    #[test]
    fn a_daily_schedule_that_has_passed_comes_due_tomorrow() {
        let now = local(2026, 11, 21, 10, 0);
        let schedule = Schedule::Daily { hour: 9, minute: 0 };
        let next = schedule.next_after(now).expect("it comes due");
        assert_eq!(next, local(2026, 11, 22, 9, 0));
    }

    #[test]
    fn a_daily_schedule_at_the_same_minute_comes_due_tomorrow() {
        let now = local(2026, 11, 21, 9, 0);
        let schedule = Schedule::Daily { hour: 9, minute: 0 };
        let next = schedule.next_after(now).expect("it comes due");
        assert_eq!(next, local(2026, 11, 22, 9, 0));
    }

    #[test]
    fn a_weekly_schedule_comes_due_on_its_day() {
        /* 2026-11-21 is a Saturday, so the next Monday is the 23rd. */
        let now = local(2026, 11, 21, 8, 0);
        let schedule = Schedule::Weekly {
            day: 0,
            hour: 9,
            minute: 0,
        };
        let next = schedule.next_after(now).expect("it comes due");
        assert_eq!(next, local(2026, 11, 23, 9, 0));
    }

    #[test]
    fn a_weekly_schedule_comes_due_a_week_later_when_the_day_has_passed() {
        /* 2026-11-21 is a Saturday, and the hour has already gone by, so
        the next Saturday is the 28th. */
        let now = local(2026, 11, 21, 10, 0);
        let schedule = Schedule::Weekly {
            day: 5,
            hour: 9,
            minute: 0,
        };
        let next = schedule.next_after(now).expect("it comes due");
        assert_eq!(next, local(2026, 11, 28, 9, 0));
    }

    #[test]
    fn an_interval_schedule_comes_due_after_its_minutes() {
        let now = local(2026, 11, 21, 8, 0);
        let schedule = Schedule::Interval { minutes: 30 };
        let next = schedule.next_after(now).expect("it comes due");
        assert_eq!(next, now + 30 * 60 * 1000);
    }

    #[test]
    fn an_interval_of_zero_is_treated_as_one_minute() {
        let now = local(2026, 11, 21, 8, 0);
        let schedule = Schedule::Interval { minutes: 0 };
        let next = schedule.next_after(now).expect("it comes due");
        assert_eq!(next, now + 60 * 1000);
    }

    #[test]
    fn a_one_time_schedule_comes_due_once_and_then_never_again() {
        let now = local(2026, 11, 21, 8, 0);
        let at = local(2026, 11, 21, 9, 0);
        let schedule = Schedule::Once { at };
        assert_eq!(schedule.next_after(now), Some(at));
        assert_eq!(schedule.next_after(at), None);
    }

    #[test]
    fn a_schedule_is_described_the_way_the_screen_shows_it() {
        assert_eq!(
            Schedule::Daily { hour: 9, minute: 0 }.describe(),
            "Every day at 09:00"
        );
        assert_eq!(
            Schedule::Weekly {
                day: 2,
                hour: 14,
                minute: 30
            }
            .describe(),
            "Every Wed at 14:30"
        );
        assert_eq!(
            Schedule::Interval { minutes: 60 }.describe(),
            "Every 60 minutes"
        );
    }

    #[test]
    fn a_time_is_read_and_a_bad_one_is_refused() {
        assert_eq!(parse_time("09:30"), Some((9, 30)));
        assert_eq!(parse_time(" 9:05 "), Some((9, 5)));
        assert_eq!(parse_time("24:00"), None);
        assert_eq!(parse_time("09:60"), None);
        assert_eq!(parse_time("nine"), None);
    }

    #[test]
    fn a_day_is_read_and_a_bad_one_is_refused() {
        assert_eq!(parse_day("Mon"), Some(0));
        assert_eq!(parse_day("sun"), Some(6));
        assert_eq!(parse_day("Funday"), None);
    }

    #[test]
    fn a_one_time_moment_is_taken_to_mean_tomorrow_when_today_has_passed() {
        let now = local(2026, 11, 21, 10, 0);
        let at = parse_once("09:00", now).expect("the moment is read");
        assert_eq!(at, local(2026, 11, 22, 9, 0));
    }

    #[test]
    fn a_one_time_moment_stays_today_when_it_is_still_to_come() {
        let now = local(2026, 11, 21, 8, 0);
        let at = parse_once("09:00", now).expect("the moment is read");
        assert_eq!(at, local(2026, 11, 21, 9, 0));
    }

    #[test]
    fn an_automation_is_stored_and_read_back() {
        let (_dir, store) = store();
        let automation = Automation::new(
            "Morning summary".to_string(),
            "Summarise yesterday".to_string(),
            "E:/work".to_string(),
            Schedule::Daily { hour: 9, minute: 0 },
            1_000,
        );
        store.put_automation(&automation).unwrap();

        let read = store.automation(&automation.id).unwrap().unwrap();
        assert_eq!(read.name, "Morning summary");
        assert_eq!(read.prompt, "Summarise yesterday");
        assert_eq!(read.workspace, "E:/work");
        assert!(read.enabled);
        assert!(read.next_run_at.is_some());
    }

    #[test]
    fn an_automation_survives_a_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("automations.redb");
        {
            let store = AutomationStore::open(&path).unwrap();
            store
                .put_automation(&Automation::new(
                    "Durable".to_string(),
                    "Do the thing".to_string(),
                    "E:/work".to_string(),
                    Schedule::Interval { minutes: 60 },
                    1_000,
                ))
                .unwrap();
        }
        let reopened = AutomationStore::open(&path).unwrap();
        assert_eq!(reopened.automations().unwrap().len(), 1);
        assert_eq!(reopened.automations().unwrap()[0].name, "Durable");
    }

    #[test]
    fn the_runs_of_an_automation_come_back_newest_first() {
        let (_dir, store) = store();
        let automation = Automation::new(
            "Morning summary".to_string(),
            "Summarise yesterday".to_string(),
            "E:/work".to_string(),
            Schedule::Daily { hour: 9, minute: 0 },
            1_000,
        );
        store.put_automation(&automation).unwrap();

        for step in 0..3 {
            let mut run = AutomationRun::start(&automation.id, 1_000 + step);
            run.status = RunStatus::Succeeded;
            store.put_run(&run).unwrap();
        }

        let runs = store.runs(&automation.id).unwrap();
        assert_eq!(runs.len(), 3);
        assert_eq!(runs[0].started_at, 1_002);
        assert_eq!(runs[2].started_at, 1_000);
    }

    #[test]
    fn removing_an_automation_takes_its_runs_with_it() {
        let (_dir, store) = store();
        let automation = Automation::new(
            "Morning summary".to_string(),
            "Summarise yesterday".to_string(),
            "E:/work".to_string(),
            Schedule::Daily { hour: 9, minute: 0 },
            1_000,
        );
        store.put_automation(&automation).unwrap();
        store
            .put_run(&AutomationRun::start(&automation.id, 1_000))
            .unwrap();

        assert!(store.remove_automation(&automation.id).unwrap());
        assert!(store.automation(&automation.id).unwrap().is_none());
        assert!(store.runs(&automation.id).unwrap().is_empty());
    }

    #[test]
    fn an_automation_is_due_only_when_it_is_enabled_and_the_time_has_come() {
        let mut automation = Automation::new(
            "Morning summary".to_string(),
            "Summarise yesterday".to_string(),
            "E:/work".to_string(),
            Schedule::Daily { hour: 9, minute: 0 },
            1_000,
        );
        automation.next_run_at = Some(2_000);
        assert!(!automation.is_due(1_999));
        assert!(automation.is_due(2_000));
        automation.enabled = false;
        assert!(!automation.is_due(2_000));
    }

    #[test]
    fn a_run_status_round_trips_through_its_name() {
        for status in [
            RunStatus::Running,
            RunStatus::Succeeded,
            RunStatus::Failed,
            RunStatus::Missed,
            RunStatus::Cancelled,
        ] {
            assert_eq!(RunStatus::parse(status.as_str()), Some(status));
        }
        assert_eq!(RunStatus::parse("nonsense"), None);
    }
    // --- Clock changes (America/New_York) --------------------------------
    // 2026: clocks spring forward on 8 March (02:00 -> 03:00, so 02:30
    // never happens) and fall back on 1 November (02:00 -> 01:00, so
    // 01:30 happens twice).

    fn new_york(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> i64 {
        chrono_tz::America::New_York
            .with_ymd_and_hms(year, month, day, hour, minute, 0)
            .earliest()
            .expect("the moment exists")
            .timestamp_millis()
    }

    #[test]
    fn a_daily_schedule_skips_the_spring_forward_gap() {
        let zone = chrono_tz::America::New_York;
        // The evening before: tomorrow's 02:30 is in the gap, so the next
        // run is the day after, not never.
        let next = next_local_time_in(&zone, new_york(2026, 3, 7, 12, 0), 2, 30, |_| true)
            .expect("the schedule survives the gap");
        assert_eq!(next, new_york(2026, 3, 9, 2, 30));

        // Asked on the gap day itself, before the clocks move.
        let next = next_local_time_in(&zone, new_york(2026, 3, 8, 0, 30), 2, 30, |_| true)
            .expect("the schedule survives the gap");
        assert_eq!(next, new_york(2026, 3, 9, 2, 30));
    }

    #[test]
    fn a_weekly_schedule_skips_the_spring_forward_gap() {
        let zone = chrono_tz::America::New_York;
        // 8 March 2026 is a Sunday; a Sunday 02:30 schedule asked for on
        // Saturday lands on the following Sunday.
        let next = next_local_time_in(&zone, new_york(2026, 3, 7, 12, 0), 2, 30, |candidate| {
            candidate.weekday().num_days_from_monday() == 6
        })
        .expect("the schedule survives the gap");
        assert_eq!(next, new_york(2026, 3, 15, 2, 30));
    }

    #[test]
    fn a_daily_schedule_takes_the_earlier_fall_back_instant() {
        let zone = chrono_tz::America::New_York;
        let next = next_local_time_in(&zone, new_york(2026, 10, 31, 12, 0), 1, 30, |_| true)
            .expect("the ambiguous time resolves");
        // The earlier 01:30 is still on daylight time (UTC-4): 05:30 UTC.
        let expected = chrono::Utc
            .with_ymd_and_hms(2026, 11, 1, 5, 30, 0)
            .single()
            .expect("the moment exists")
            .timestamp_millis();
        assert_eq!(next, expected);
    }

    #[test]
    fn a_one_time_moment_rolls_over_the_spring_forward_gap() {
        let zone = chrono_tz::America::New_York;
        let at =
            parse_once_in(&zone, "02:30", new_york(2026, 3, 8, 0, 30)).expect("the moment is read");
        assert_eq!(at, new_york(2026, 3, 9, 2, 30));
    }

    #[test]
    fn a_one_time_moment_takes_the_earlier_fall_back_instant() {
        let zone = chrono_tz::America::New_York;
        let at = parse_once_in(&zone, "01:30", new_york(2026, 10, 31, 12, 0))
            .expect("the moment is read");
        let expected = chrono::Utc
            .with_ymd_and_hms(2026, 11, 1, 5, 30, 0)
            .single()
            .expect("the moment exists")
            .timestamp_millis();
        assert_eq!(at, expected);
    }
}
