//! The scheduler: runs automations when their time comes.
//!
//! A run goes through the same chat path a typed message uses, so it obeys
//! the same engine choice and the same approval gate. Nothing is approved
//! on its own: an action that needs permission waits for the person exactly
//! as it would in an interactive chat.
//!
//! The scheduler wakes on a timer, reads the automations from the store and
//! deals with the ones that are due. A run that was due before the app
//! started is recorded as missed rather than made after the fact, so opening
//! the app never produces a burst of runs nobody asked for.

use std::time::Duration;

use xeloxy_core::now_ms;
use xeloxy_tasks::automation::{
    after_failure, after_missed, after_success, due_action, Automation, AutomationRun, Due,
    RunStatus,
};

use crate::chat::ChatRequest;
use crate::state::SharedState;

/// How often the scheduler looks for automations that are due.
const TICK_MS: u64 = 30_000;

/// Run one automation now, whether or not its time has come.
///
/// The answer lands in a conversation of its own, in the automation's
/// workspace. The conversation is remembered on the automation, so a later
/// run continues the same thread. The schedule is not moved here: a run the
/// person asked for does not use up the next scheduled slot.
pub async fn run_now(state: &SharedState, automation: &Automation) -> AutomationRun {
    let now = now_ms() as i64;
    let mut run = AutomationRun::start(&automation.id, now);

    // Reuse the conversation this automation already uses when it is still
    // there. Otherwise make a new one in the automation's workspace, so the
    // run belongs where the person said it does.
    let conversation = match automation.conversation.as_deref() {
        Some(id) if state.sessions.read().await.get(id).is_some() => Some(id.to_string()),
        _ => {
            let store = state.sessions.read().await;
            match store.create(
                &automation.name,
                &automation.workspace,
                None,
                None,
                Default::default(),
            ) {
                Ok(session) => Some(session.id),
                Err(err) => {
                    run.status = RunStatus::Failed;
                    run.detail = format!("The conversation could not be made: {err}");
                    run.finished_at = Some(now_ms() as i64);
                    let _ = state.automations.put_run(&run);
                    return run;
                }
            }
        }
    };

    let request = ChatRequest {
        message: automation.prompt.clone(),
        conversation: conversation.clone(),
        model: None,
        effort: None,
        engine: None,
        run_id: Some(run.id.clone()),
        image: None,
        workspace: Some(automation.workspace.clone()).filter(|folder| !folder.trim().is_empty()),
    };

    match crate::chat::handle(state, request).await {
        Ok(reply) => {
            run.status = RunStatus::Succeeded;
            run.conversation = Some(reply.conversation.clone());
            run.reply = reply.reply;
        }
        Err(err) => {
            run.status = RunStatus::Failed;
            run.detail = err.to_string();
        }
    }
    run.finished_at = Some(now_ms() as i64);

    // Remember where the answer landed. A failed run keeps the conversation
    // it had, so the next attempt can continue the same thread.
    let mut updated = automation.clone();
    if run.conversation.is_some() {
        updated.conversation = run.conversation.clone();
    }
    updated.last_run_at = Some(now);
    let _ = state.automations.put_automation(&updated);
    let _ = state.automations.put_run(&run);

    run
}

/// Run an automation whose time has come, then move its schedule on.
async fn run_due(state: &SharedState, automation: &Automation) {
    let run = run_now(state, automation).await;
    let now = now_ms() as i64;
    let mut updated = state
        .automations
        .automation(&automation.id)
        .ok()
        .flatten()
        .unwrap_or_else(|| automation.clone());
    match run.status {
        RunStatus::Succeeded => after_success(&mut updated, now),
        RunStatus::Failed => {
            after_failure(&mut updated, now);
        }
        _ => {}
    }
    let _ = state.automations.put_automation(&updated);
}

/// Look for automations that are due and deal with each one.
pub async fn scan_due(state: &SharedState) {
    let now = now_ms() as i64;
    let started = now - state.started_at.elapsed().as_millis() as i64;
    let automations = state.automations.automations().unwrap_or_default();
    for automation in automations {
        match due_action(&automation, now, started) {
            Some(Due::Missed) => {
                let mut run = AutomationRun::start(&automation.id, now);
                run.status = RunStatus::Missed;
                run.finished_at = Some(now);
                let _ = state.automations.put_run(&run);
                let mut updated = automation.clone();
                after_missed(&mut updated, now);
                let _ = state.automations.put_automation(&updated);
            }
            Some(Due::Run) => run_due(state, &automation).await,
            None => {}
        }
    }
}

/// Start the scheduler in the background.
pub fn spawn(state: SharedState) {
    tokio::spawn(async move {
        loop {
            scan_due(&state).await;
            tokio::time::sleep(Duration::from_millis(TICK_MS)).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AppState;
    use std::sync::Arc;
    use xeloxy_core::XeloxyPaths;
    use xeloxy_security::CredentialVault;
    use xeloxy_tasks::automation::Schedule;

    async fn test_state(dir: &std::path::Path) -> SharedState {
        let prefix = format!("XELOXY-test-{}/", uuid::Uuid::new_v4());
        let vault = CredentialVault::with_prefix_and_index_dir(prefix, dir.join("vault-index"));
        let paths = XeloxyPaths::new(dir.join("profile"));
        Arc::new(
            AppState::bootstrap_with_vault(paths, vault)
                .await
                .expect("the state starts"),
        )
    }

    fn automation(name: &str, next_run_at: i64) -> Automation {
        let mut automation = Automation::new(
            name.to_string(),
            "Do the thing".to_string(),
            "E:/work".to_string(),
            Schedule::Interval { minutes: 60 },
            next_run_at - 60_000,
        );
        automation.next_run_at = Some(next_run_at);
        automation
    }

    #[tokio::test]
    async fn a_run_due_before_the_app_started_is_recorded_as_missed() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;
        let now = now_ms() as i64;
        let item = automation("Old", now - 5_000);
        state.automations.put_automation(&item).unwrap();

        scan_due(&state).await;

        let runs = state.automations.runs(&item.id).unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].status, RunStatus::Missed);
        let updated = state.automations.automation(&item.id).unwrap().unwrap();
        assert!(updated.next_run_at.is_some_and(|at| at > now));
    }

    #[tokio::test]
    async fn an_automation_that_is_not_due_is_left_alone() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;
        let now = now_ms() as i64;
        let item = automation("Later", now + 60_000);
        state.automations.put_automation(&item).unwrap();

        scan_due(&state).await;

        assert!(state.automations.runs(&item.id).unwrap().is_empty());
        let unchanged = state.automations.automation(&item.id).unwrap().unwrap();
        assert_eq!(unchanged.next_run_at, Some(now + 60_000));
    }

    #[tokio::test]
    async fn a_disabled_automation_is_not_run() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let state = test_state(dir.path()).await;
        let now = now_ms() as i64;
        let mut item = automation("Off", now - 5_000);
        item.enabled = false;
        state.automations.put_automation(&item).unwrap();

        scan_due(&state).await;

        assert!(state.automations.runs(&item.id).unwrap().is_empty());
    }
}
