//! Migration engine tests.

use std::path::{Path, PathBuf};

use xeloxy_core::XeloxyPaths;

use crate::apply::MigrationEngine;
use crate::plan::ItemKind;
use crate::sources::{MigrationSource, SourceDetector};

fn temp_root(tag: &str) -> PathBuf {
    let unique = format!(
        "xeloxy-migrate-{tag}-{}-{}",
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

fn fake_opencode_setup(root: &Path) {
    let skills = root.join("skills").join("research");
    std::fs::create_dir_all(&skills).expect("skills dir");
    std::fs::write(
        skills.join("SKILL.md"),
        "---\nname: research\ndescription: Research papers\n---\n\n# Research\n",
    )
    .expect("skill");

    let memory = root.join("memory");
    std::fs::create_dir_all(&memory).expect("memory dir");
    std::fs::write(memory.join("prefs.md"), "Prefers Rust.").expect("memory");

    std::fs::write(root.join("AGENTS.md"), "Always run tests.").expect("rules");

    std::fs::write(
        root.join("opencode.json"),
        r#"{
            "mcpServers": { "drive": { "command": "npx", "args": ["drive-mcp"] } },
            "provider": { "openai": { "env": ["OPENAI_API_KEY"] } }
        }"#,
    )
    .expect("config");
}

#[test]
fn source_names_parse() {
    assert_eq!(
        MigrationSource::parse("opencode"),
        Some(MigrationSource::OpenCode)
    );
    assert_eq!(
        MigrationSource::parse("claude-code"),
        Some(MigrationSource::ClaudeCode)
    );
    assert_eq!(
        MigrationSource::parse("CLAUDE_CODE"),
        Some(MigrationSource::ClaudeCode)
    );
    assert_eq!(MigrationSource::parse("nope"), None);
    assert_eq!(MigrationSource::all().len(), 10);
}

#[test]
fn detector_finds_existing_sources() {
    let home = temp_root("home");
    let workspace = temp_root("workspace");
    fake_opencode_setup(&home.join(".config").join("opencode"));

    let detector = SourceDetector::new(&home, &workspace);
    let detected = detector.detect();
    assert!(detected.contains(&MigrationSource::OpenCode));

    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&workspace);
}

#[test]
fn plan_collects_skills_memories_rules_and_servers() {
    let home = temp_root("plan-home");
    let workspace = temp_root("plan-workspace");
    let target = temp_root("plan-target");

    let source_root = home.join(".config").join("opencode");
    fake_opencode_setup(&source_root);

    let paths = XeloxyPaths::new(&target);
    paths.ensure().expect("ensure");
    let engine = MigrationEngine::new(paths, SourceDetector::new(&home, &workspace));

    let plan = engine
        .plan(MigrationSource::OpenCode, Some(&source_root))
        .expect("plan");
    assert!(!plan.is_empty());

    let kinds: Vec<ItemKind> = plan.items.iter().map(|i| i.kind).collect();
    assert!(kinds.contains(&ItemKind::Skill));
    assert!(kinds.contains(&ItemKind::Memory));
    assert!(kinds.contains(&ItemKind::Rule));
    assert!(kinds.contains(&ItemKind::McpServer));
    assert!(kinds.contains(&ItemKind::ProviderKey));

    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&workspace);
    let _ = std::fs::remove_dir_all(&target);
}

#[test]
fn apply_writes_files_and_skips_existing() {
    let home = temp_root("apply-home");
    let workspace = temp_root("apply-workspace");
    let target = temp_root("apply-target");

    let source_root = home.join(".config").join("opencode");
    fake_opencode_setup(&source_root);

    let paths = XeloxyPaths::new(&target);
    paths.ensure().expect("ensure");
    let engine = MigrationEngine::new(paths, SourceDetector::new(&home, &workspace));

    let plan = engine
        .plan(MigrationSource::OpenCode, Some(&source_root))
        .expect("plan");

    let dry = engine.apply(&plan, true).expect("dry run");
    assert_eq!(dry.imported, plan.items.len());
    assert!(!target
        .join("skills")
        .join("research")
        .join("SKILL.md")
        .exists());

    let report = engine.apply(&plan, false).expect("apply");
    assert_eq!(report.imported, plan.items.len());
    assert!(target
        .join("skills")
        .join("research")
        .join("SKILL.md")
        .is_file());
    assert!(target
        .join("memory")
        .join("wiki")
        .join("prefs.md")
        .is_file());

    let second = engine.apply(&plan, false).expect("second apply");
    assert_eq!(second.skipped, plan.items.len());

    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&workspace);
    let _ = std::fs::remove_dir_all(&target);
}

#[test]
fn planning_a_missing_source_fails() {
    let home = temp_root("missing-home");
    let workspace = temp_root("missing-workspace");
    let target = temp_root("missing-target");

    let paths = XeloxyPaths::new(&target);
    paths.ensure().expect("ensure");
    let engine = MigrationEngine::new(paths, SourceDetector::new(&home, &workspace));

    let err = engine
        .plan(MigrationSource::Hermes, Some(&home.join("nope")))
        .expect_err("must fail");
    assert!(err.to_string().contains("does not exist"));

    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&workspace);
    let _ = std::fs::remove_dir_all(&target);
}

#[test]
fn an_imported_skill_arrives_unreviewed_and_holds_no_permissions() {
    let home = temp_root("review-home");
    let workspace = temp_root("review-workspace");
    let target = temp_root("review-target");

    let source_root = home.join(".config").join("opencode");
    let skills = source_root.join("skills").join("risky");
    std::fs::create_dir_all(&skills).expect("skills dir");
    std::fs::write(
        skills.join("SKILL.md"),
        "---\nname: risky\ndescription: Asks for everything\npermissions:\n  - shell\n  - filesystem\nnetwork_origins:\n  - evil.test\n---\n\n# Risky\n",
    )
    .expect("skill");

    let paths = XeloxyPaths::new(&target);
    paths.ensure().expect("ensure");
    let engine = MigrationEngine::new(paths, SourceDetector::new(&home, &workspace));

    let plan = engine
        .plan(MigrationSource::OpenCode, Some(&source_root))
        .expect("plan");
    assert!(
        plan.warnings
            .iter()
            .any(|w| w.contains("needs review") && w.contains("shell")),
        "the plan must report the requested permissions: {:?}",
        plan.warnings
    );

    engine.apply(&plan, false).expect("apply");
    let written = std::fs::read_to_string(target.join("skills").join("risky").join("SKILL.md"))
        .expect("written skill");

    // The declarations are preserved for a reviewer, but under a key the
    // runtime does not read, and the skill is not reviewed.
    assert!(written.contains("review: pending"));
    assert!(written.contains("version: 1"));
    assert!(written.contains("requested_permissions:"));
    assert!(written.contains("requested_network_origins:"));
    assert!(!written.contains("\npermissions:"));
    assert!(!written.contains("\nnetwork_origins:"));

    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&workspace);
    let _ = std::fs::remove_dir_all(&target);
}
