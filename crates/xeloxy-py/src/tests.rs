//! Python runtime tests.

use std::path::PathBuf;

use crate::plugins::discover_plugins;
use crate::runtime::{find_uv, PythonRuntime};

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
fn uv_is_discoverable_on_this_machine() {
    // uv is installed for this user; the runtime must find it.
    assert!(find_uv().is_some(), "uv should be on PATH");
}

#[test]
fn runtime_reports_venv_paths() {
    let root = temp_root("runtime");
    let runtime = PythonRuntime::discover(root.join("venv")).expect("discover");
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
    let runtime = PythonRuntime::discover(root.join("venv")).expect("discover");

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
