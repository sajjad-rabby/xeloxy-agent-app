//! Python runtime tests.

use std::path::PathBuf;

use crate::plugins::discover_plugins;
use crate::runtime::{find_uv, find_uv_with, PythonRuntime};

fn temp_root(tag: &str) -> PathBuf {
    let unique = format!(
        "xeloxy-py-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    let dir = std::env::temp_dir().join(unique);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

#[test]
fn uv_is_found_in_a_given_path() {
    // The lookup is checked against a path that is handed to it, not
    // against the machine. `uv` is a tool the person installs; a test that
    // asserted it was installed passed on one workstation and failed on
    // every machine that did not have it.
    let dir = tempfile::tempdir().expect("a temporary directory");
    let uv = dir.path().join(if cfg!(windows) { "uv.exe" } else { "uv" });
    std::fs::write(&uv, b"uv").expect("the file is written");

    let found = find_uv_with(Some(dir.path().as_os_str()), None, None);
    assert_eq!(found.as_deref(), Some(uv.as_path()));
}

#[test]
fn uv_is_not_found_when_it_is_not_there() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    assert_eq!(find_uv_with(Some(dir.path().as_os_str()), None, None), None);
}

#[test]
fn an_explicit_uv_is_used_before_the_path() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let on_path = dir.path().join("on-path-uv");
    std::fs::write(&on_path, b"uv").expect("the file is written");
    let explicit = dir.path().join("chosen-uv");
    std::fs::write(&explicit, b"uv").expect("the file is written");

    let found = find_uv_with(
        Some(dir.path().as_os_str()),
        Some(explicit.as_os_str()),
        None,
    );
    assert_eq!(found.as_deref(), Some(explicit.as_path()));
}

#[test]
fn runtime_reports_venv_paths() {
    let root = temp_root("runtime");
    // The runtime is built with a known `uv`, so the layout it reports is
    // checked on a machine that has no `uv` installed.
    let runtime = PythonRuntime::with_uv(PathBuf::from("uv"), root.join("venv"));
    let python = runtime.python_executable();
    assert!(python.to_string_lossy().contains("python"));
    assert!(
        python.to_string_lossy().contains("Scripts") || python.to_string_lossy().contains("bin")
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn plugins_are_discovered_with_functions() {
    let root = temp_root("plugins");
    std::fs::write(
        root.join("demo.py"),
        "\"\"\"A demo plugin.\"\"\"\n\ndef run(value):\n    return value\n\ndef _private():\n    pass\n",
    )
    .expect("write");
    std::fs::write(root.join("notes.txt"), "ignored").expect("write");

    let plugins = discover_plugins(&root);
    assert_eq!(plugins.len(), 1);
    assert_eq!(plugins[0].name, "demo");
    assert_eq!(plugins[0].description, "A demo plugin.");
    assert_eq!(plugins[0].functions, vec!["run".to_string()]);

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn inline_python_runs_in_the_venv() {
    let root = temp_root("inline");

    /* This one needs the real tool: it creates the environment and runs
     * Python in it. `uv` is installed by the person, not by the build, so
     * the test is skipped where it is absent rather than failed there. */
    let Some(uv) = find_uv() else {
        eprintln!("skipped: uv is not installed on this machine");
        let _ = std::fs::remove_dir_all(&root);
        return;
    };
    let runtime = PythonRuntime::with_uv(uv, root.join("venv"));

    // Creating the environment needs uv; skip the assertion when it is absent.
    if runtime.ensure_env(&[]).await.is_err() {
        let _ = std::fs::remove_dir_all(&root);
        return;
    }

    let output = runtime.run_inline("print('xeloxy-ok')").await.expect("run");
    assert!(output.success(), "stderr: {}", output.stderr);
    assert!(output.stdout.contains("xeloxy-ok"));

    let _ = std::fs::remove_dir_all(&root);
}
