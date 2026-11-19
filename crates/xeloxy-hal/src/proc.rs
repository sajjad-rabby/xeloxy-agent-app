//! Child processes that cannot hang the hardware inventory.
//!
//! The inventory runs inside the desktop application, which asks for it
//! from async handlers. A child that never exits — a CLI waiting on a
//! server that is down, a driver tool wedged on a busy adapter — must not
//! be able to park a thread forever. Every capture here runs against a
//! deadline and kills the child when the deadline passes.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use xeloxy_core::HideConsole;

/// How long a captured child may run before it is killed.
const CHILD_LIMIT: Duration = Duration::from_secs(15);

/// How long the stdout reader may take to drain after the child is gone.
///
/// A grandchild that inherited the pipe can hold it open. When the drain
/// deadline passes the text read so far is used and the reader thread is
/// left to finish on its own, so a stuck pipe cannot park this thread too.
const DRAIN_LIMIT: Duration = Duration::from_secs(2);

/// Run `program` with `args`, capture stdout, and bound the whole thing.
///
/// Returns `None` when the child could not be spawned or ran past the
/// deadline, and `(false, text)` when it exited with a failure. The caller
/// decides what an empty output means.
pub(crate) fn run_captured(program: &Path, args: &[&str]) -> Option<(bool, String)> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .hide_console()
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let (send, recv) = mpsc::channel();
    std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stdout.read_to_string(&mut text);
        let _ = send.send(text);
    });

    let started = Instant::now();
    let success = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) => {
                if started.elapsed() >= CHILD_LIMIT {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(_) => return None,
        }
    };
    let text = recv.recv_timeout(DRAIN_LIMIT).unwrap_or_default();
    Some((success, text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fast_child_is_captured() {
        let outcome = if cfg!(windows) {
            run_captured(Path::new("cmd"), &["/c", "echo", "hi"])
        } else {
            run_captured(Path::new("echo"), &["hi"])
        };
        let (success, text) = outcome.expect("the child ran");
        assert!(success);
        assert_eq!(text.trim(), "hi");
    }

    #[test]
    fn a_failing_child_reports_failure() {
        let outcome = if cfg!(windows) {
            run_captured(Path::new("cmd"), &["/c", "exit", "3"])
        } else {
            run_captured(Path::new("false"), &[])
        };
        let (success, _) = outcome.expect("the child ran");
        assert!(!success);
    }

    #[test]
    fn a_missing_program_is_none() {
        let outcome = run_captured(Path::new("xeloxy-no-such-program-4b2f"), &[]);
        assert!(outcome.is_none());
    }
}
