//! Migration engine tests.
//!
//! Every source XELOXY claims to import from has a fixture here, so the
//! support matrix is backed by a test rather than by a promise.

use std::path::{Path, PathBuf};

use xeloxy_core::XeloxyPaths;
use xeloxy_memory::MemoryStore;

use crate::apply::MigrationEngine;
use crate::plan::{ItemKind, MigrationItem, MigrationPayload, MigrationPlan, ProviderKeyImport};
use crate::sources::{MigrationSource, SourceDetector};
use crate::support::{support_matrix, SupportLevel};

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

fn write(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("parent dir");
    }
    std::fs::write(path, content).expect("write fixture");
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

/// Build a fixture for one source and return its root.
fn fake_setup(source: MigrationSource, root: &Path) {
    match source {
        MigrationSource::OpenCode => {
            fake_opencode_setup(root);
        }
        MigrationSource::ClaudeCode => {
            write(
                &root.join("skills").join("notes").join("SKILL.md"),
                "---\nname: notes\ndescription: Take notes\n---\n\n# Notes\n",
            );
            write(&root.join("memory").join("facts.md"), "The build is green.");
            write(&root.join("CLAUDE.md"), "Prefer small commits.");
            write(
                &root.join("claude_desktop_config.json"),
                r#"{"mcpServers":{"files":{"command":"npx","args":["@modelcontextprotocol/server-filesystem"]}}}"#,
            );
        }
        MigrationSource::OpenClaw => {
            write(
                &root.join("skills").join("scan").join("SKILL.md"),
                "---\nname: scan\ndescription: Scan a repo\n---\n\n# Scan\n",
            );
            write(
                &root.join("memory").join("scan.md"),
                "Scans are slow on big repos.",
            );
            write(&root.join("AGENTS.md"), "Scan before editing.");
            write(
                &root.join("openclaw.json"),
                r#"{"mcpServers":{"git":{"command":"uvx","args":["mcp-server-git"]}}}"#,
            );
        }
        MigrationSource::Cursor => {
            write(
                &root.join("skills").join("refactor").join("SKILL.md"),
                "---\nname: refactor\ndescription: Refactor a module\n---\n\n# Refactor\n",
            );
            write(
                &root.join("memory").join("style.md"),
                "Cursor prefers small files.",
            );
            write(&root.join(".cursorrules"), "Use tabs.");
            write(
                &root.join(".cursor").join("rules").join("style.mdc"),
                "---\ndescription: house style\n---\n\nUse two spaces.\n",
            );
            write(
                &root.join("mcp.json"),
                r#"{"mcpServers":{"context7":{"url":"https://mcp.context7.com/mcp"}}}"#,
            );
        }
        MigrationSource::Windsurf => {
            write(
                &root.join("skills").join("plan").join("SKILL.md"),
                "---\nname: plan\ndescription: Plan a change\n---\n\n# Plan\n",
            );
            write(
                &root.join("memory").join("plan.md"),
                "Plans live in memory.",
            );
            write(&root.join(".windsurfrules"), "Plan before coding.");
            write(
                &root.join("mcp.json"),
                r#"{"mcpServers":{"fetch":{"command":"uvx","args":["mcp-server-fetch"]}}}"#,
            );
        }
        MigrationSource::Cline => {
            write(
                &root.join("skills").join("review").join("SKILL.md"),
                "---\nname: review\ndescription: Review a diff\n---\n\n# Review\n",
            );
            write(
                &root.join("memory").join("review.md"),
                "Reviews need context.",
            );
            write(&root.join(".clinerules"), "Read the whole file first.");
            write(
                &root.join(".mcp.json"),
                r#"{"mcpServers":{"github":{"command":"npx","args":["@modelcontextprotocol/server-github"]}}}"#,
            );
        }
        MigrationSource::Dot => {
            write(
                &root.join("skills").join("lint").join("SKILL.md"),
                "---\nname: lint\ndescription: Run the linter\n---\n\n# Lint\n",
            );
            write(&root.join("memory").join("lint.md"), "Lint runs on save.");
            write(&root.join("AGENTS.md"), "Lint before commit.");
            write(
                &root.join(".mcp.json"),
                r#"{"mcpServers":{"time":{"command":"uvx","args":["mcp-server-time"]}}}"#,
            );
        }
        MigrationSource::Laya => {
            write(
                &root.join("skills").join("research").join("SKILL.md"),
                "---\nname: research\ndescription: Research a topic\n---\n\n# Research\n",
            );
            write(
                &root.join("memory").join("research.md"),
                "Research notes are kept.",
            );
            write(&root.join("AGENTS.md"), "Cite every source.");
            write(
                &root.join("config.json"),
                r#"{"mcpServers":{"linear":{"command":"npx","args":["linear-mcp"]}}}"#,
            );
        }
    }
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
    assert_eq!(MigrationSource::all().len(), 8);
}

#[test]
fn the_json_names_parse_back() {
    // The API writes the serde names; the UI sends them back unchanged.
    for source in MigrationSource::all() {
        assert_eq!(
            MigrationSource::parse(source.serde_name()),
            Some(source),
            "{} parses back",
            source.serde_name()
        );
    }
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
    let engine = MigrationEngine::new(paths.clone(), SourceDetector::new(&home, &workspace));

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
fn every_source_has_a_fixture_that_plans() {
    for source in MigrationSource::all() {
        let home = temp_root("fixture-home");
        let workspace = temp_root("fixture-workspace");
        let target = temp_root("fixture-target");
        let source_root = home.join(source.as_str());
        fake_setup(source, &source_root);

        let paths = XeloxyPaths::new(&target);
        paths.ensure().expect("ensure");
        let engine = MigrationEngine::new(paths.clone(), SourceDetector::new(&home, &workspace));

        let plan = engine.plan(source, Some(&source_root)).expect("plan");
        let kinds: Vec<ItemKind> = plan.items.iter().map(|i| i.kind).collect();

        assert!(
            kinds.contains(&ItemKind::Skill),
            "{source:?} fixture must yield a skill"
        );
        assert!(
            kinds.contains(&ItemKind::Memory),
            "{source:?} fixture must yield a memory"
        );
        assert!(
            kinds.contains(&ItemKind::Rule),
            "{source:?} fixture must yield a rule"
        );
        assert!(
            kinds.contains(&ItemKind::McpServer),
            "{source:?} fixture must yield MCP servers"
        );

        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&workspace);
        let _ = std::fs::remove_dir_all(&target);
    }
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
    let engine = MigrationEngine::new(paths.clone(), SourceDetector::new(&home, &workspace));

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
        .join("opencode-prefs.md")
        .is_file());

    let second = engine.apply(&plan, false).expect("second apply");
    let merging = plan.items.iter().filter(|item| item.merges()).count();
    assert_eq!(second.skipped, plan.items.len() - merging);
    assert_eq!(second.imported, merging);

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
    let engine = MigrationEngine::new(paths.clone(), SourceDetector::new(&home, &workspace));

    let err = engine
        .plan(MigrationSource::Cline, Some(&home.join("nope")))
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
    let engine = MigrationEngine::new(paths.clone(), SourceDetector::new(&home, &workspace));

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

#[test]
fn an_imported_memory_becomes_an_attributed_wiki_page() {
    let home = temp_root("wiki-home");
    let workspace = temp_root("wiki-workspace");
    let target = temp_root("wiki-target");

    let source_root = home.join(".config").join("opencode");
    fake_opencode_setup(&source_root);

    let paths = XeloxyPaths::new(&target);
    paths.ensure().expect("ensure");
    let engine = MigrationEngine::new(paths.clone(), SourceDetector::new(&home, &workspace));

    let plan = engine
        .plan(MigrationSource::OpenCode, Some(&source_root))
        .expect("plan");
    let report = engine.apply(&plan, false).expect("apply");
    assert!(
        report.reindexed,
        "the index must be rebuilt after an import"
    );

    let page =
        std::fs::read_to_string(target.join("memory").join("wiki").join("opencode-prefs.md"))
            .expect("wiki page");
    assert!(page.starts_with("---"));
    assert!(page.contains("source: migration:opencode"));
    assert!(page.contains("title: prefs"));
    assert!(page.contains("Prefers Rust."));

    // The page has to be findable, not just present on disk.
    let store = MemoryStore::new(&paths);
    let hits = futures_block_on(store.search("Rust", 10)).expect("search");
    assert!(
        hits.iter().any(|hit| hit.title.contains("prefs")),
        "the imported memory must be searchable: {hits:?}"
    );

    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&workspace);
    let _ = std::fs::remove_dir_all(&target);
}

#[test]
fn an_imported_rule_becomes_a_wiki_page_rather_than_a_dead_file() {
    let home = temp_root("rule-home");
    let workspace = temp_root("rule-workspace");
    let target = temp_root("rule-target");

    let source_root = home.join(".config").join("opencode");
    fake_opencode_setup(&source_root);

    let paths = XeloxyPaths::new(&target);
    paths.ensure().expect("ensure");
    let engine = MigrationEngine::new(paths.clone(), SourceDetector::new(&home, &workspace));

    let plan = engine
        .plan(MigrationSource::OpenCode, Some(&source_root))
        .expect("plan");
    engine.apply(&plan, false).expect("apply");

    let page = target
        .join("memory")
        .join("wiki")
        .join("opencode-rule-agents-md.md");
    assert!(page.is_file(), "the rule must land in the wiki");
    let text = std::fs::read_to_string(&page).expect("rule page");
    assert!(text.contains("Always run tests."));
    assert!(text.contains("source: migration:opencode"));

    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&workspace);
    let _ = std::fs::remove_dir_all(&target);
}

#[test]
fn imported_mcp_servers_land_in_the_registry_the_runtime_reads() {
    let home = temp_root("mcp-home");
    let workspace = temp_root("mcp-workspace");
    let target = temp_root("mcp-target");

    let source_root = home.join(".config").join("opencode");
    fake_opencode_setup(&source_root);

    let paths = XeloxyPaths::new(&target);
    paths.ensure().expect("ensure");
    let engine = MigrationEngine::new(paths.clone(), SourceDetector::new(&home, &workspace));

    let plan = engine
        .plan(MigrationSource::OpenCode, Some(&source_root))
        .expect("plan");
    engine.apply(&plan, false).expect("apply");

    let registry_path = paths.mcp_servers_file();
    assert!(registry_path.is_file(), "the registry must exist");

    // The registry has to load with the real type the supervisor uses.
    let registry = xeloxy_mcp::McpRegistry::load(&registry_path).expect("registry loads");
    assert_eq!(registry.servers().len(), 1);
    let server = &registry.servers()[0];
    assert_eq!(server.id, "drive");
    assert!(!server.reviewed, "an imported server must await review");
    assert!(server.permissions.is_empty());

    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&workspace);
    let _ = std::fs::remove_dir_all(&target);
}

#[test]
fn an_imported_mcp_server_does_not_overwrite_one_that_is_already_there() {
    let home = temp_root("mcp2-home");
    let workspace = temp_root("mcp2-workspace");
    let target = temp_root("mcp2-target");

    let source_root = home.join(".config").join("opencode");
    fake_opencode_setup(&source_root);

    let paths = XeloxyPaths::new(&target);
    paths.ensure().expect("ensure");

    let existing = serde_json::json!({
        "servers": [{
            "id": "drive",
            "name": "drive",
            "transport": { "type": "stdio", "command": "existing", "args": [], "env": [] },
            "enabled": true,
            "permissions": [],
            "network": { "type": "disabled" },
            "origin": "user_configured",
            "reviewed": true
        }]
    });
    std::fs::write(
        paths.mcp_servers_file(),
        serde_json::to_string_pretty(&existing).expect("json"),
    )
    .expect("seed registry");

    let engine = MigrationEngine::new(paths.clone(), SourceDetector::new(&home, &workspace));
    let plan = engine
        .plan(MigrationSource::OpenCode, Some(&source_root))
        .expect("plan");
    engine.apply(&plan, false).expect("apply");

    let registry =
        xeloxy_mcp::McpRegistry::load(&paths.mcp_servers_file()).expect("registry loads");
    assert_eq!(registry.servers().len(), 1);
    assert!(
        registry.servers()[0].reviewed,
        "the server that was already there must keep its review state"
    );

    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&workspace);
    let _ = std::fs::remove_dir_all(&target);
}

/// An engine and plan that merge one MCP server into `target`.
fn mcp_merge_plan(target: PathBuf) -> MigrationPlan {
    let mut plan = MigrationPlan::new(MigrationSource::OpenCode);
    plan.items.push(MigrationItem {
        kind: ItemKind::McpServer,
        source_path: PathBuf::from("source.json"),
        target_path: target,
        payload: MigrationPayload::McpServers {
            servers: vec![serde_json::json!({ "id": "drive" })],
        },
        label: "MCP servers".to_string(),
    });
    plan
}

/// An engine and plan that merge one provider key into `target`.
fn provider_merge_plan(target: PathBuf) -> MigrationPlan {
    let mut plan = MigrationPlan::new(MigrationSource::OpenCode);
    plan.items.push(MigrationItem {
        kind: ItemKind::ProviderKey,
        source_path: PathBuf::from("source.json"),
        target_path: target,
        payload: MigrationPayload::ProviderKeys {
            keys: vec![ProviderKeyImport {
                provider: "openai".to_string(),
                env_key: "OPENAI_API_KEY".to_string(),
                value: None,
            }],
        },
        label: "provider keys".to_string(),
    });
    plan
}

#[test]
fn a_malformed_mcp_registry_errors_instead_of_panicking_or_losing_data() {
    for existing in ["[]", r#"{"servers":{"a":1}}"#, r#""just a string""#] {
        let home = temp_root("bad-registry-home");
        let workspace = temp_root("bad-registry-workspace");
        let target = temp_root("bad-registry-target");
        let paths = XeloxyPaths::new(&target);
        paths.ensure().expect("ensure");
        let registry = paths.mcp_servers_file();
        write(&registry, existing);

        let engine = MigrationEngine::new(paths, SourceDetector::new(&home, &workspace));
        let err = engine
            .apply(&mcp_merge_plan(registry.clone()), false)
            .expect_err("a malformed registry must be refused");
        assert!(err.to_string().contains("left unchanged"), "{err}");
        assert_eq!(
            std::fs::read_to_string(&registry).expect("registry"),
            existing,
            "the existing registry must not be rewritten"
        );

        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&workspace);
        let _ = std::fs::remove_dir_all(&target);
    }
}

#[test]
fn a_malformed_provider_manifest_errors_instead_of_panicking_or_losing_data() {
    for existing in ["[]", r#"{"providers":{"a":1}}"#] {
        let home = temp_root("bad-manifest-home");
        let workspace = temp_root("bad-manifest-workspace");
        let target = temp_root("bad-manifest-target");
        let paths = XeloxyPaths::new(&target);
        paths.ensure().expect("ensure");
        let manifest = target.join("config").join("provider-keys.json");
        write(&manifest, existing);

        let engine = MigrationEngine::new(paths, SourceDetector::new(&home, &workspace));
        let err = engine
            .apply(&provider_merge_plan(manifest.clone()), false)
            .expect_err("a malformed manifest must be refused");
        assert!(err.to_string().contains("left unchanged"), "{err}");
        assert_eq!(
            std::fs::read_to_string(&manifest).expect("manifest"),
            existing,
            "the existing manifest must not be rewritten"
        );

        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&workspace);
        let _ = std::fs::remove_dir_all(&target);
    }
}

#[test]
fn an_imported_provider_key_never_lands_on_disk() {
    /* The credential manager is machine-global, so this test is
    serialized against every other test that touches it. */
    let _guard = xeloxy_security::test_support::vault_guard();
    let home = temp_root("key-home");
    let workspace = temp_root("key-workspace");
    let target = temp_root("key-target");

    let source_root = home.join(".config").join("opencode");
    /* Every run uses its own credential name, so two runs of this test, or
    another test that touches the store, can never write to the same
    target. */
    let key_name = format!(
        "XELOXY_TEST_MIGRATION_KEY_{}",
        uuid::Uuid::new_v4().simple()
    );
    let vault_name = format!("provider/{key_name}");
    let manifest_source = format!(
        r#"{{
            "mcpServers": {{}},
            "provider": {{ "openai": {{ "env": ["{key_name}"], "apiKey": "sk-secret-value" }} }}
        }}"#,
        key_name = key_name
    );
    write(&source_root.join("opencode.json"), &manifest_source);

    let paths = XeloxyPaths::new(&target);
    paths.ensure().expect("ensure");
    // An isolated vault keeps the imported key out of the real profile and
    // out of the way of other runs. The vault removes its own entries when
    // it goes, so a failed test cannot leave a credential behind.
    let index_dir = tempfile::tempdir().expect("a temporary index directory");
    let vault = xeloxy_security::test_support::test_vault("migrate", index_dir.path());
    let engine = MigrationEngine::new(paths.clone(), SourceDetector::new(&home, &workspace))
        .with_vault(vault.clone());

    let plan = engine
        .plan(MigrationSource::OpenCode, Some(&source_root))
        .expect("plan");
    let report = engine.apply(&plan, false).expect("apply");
    assert_eq!(report.keys_imported, 1);

    let manifest = std::fs::read_to_string(target.join("config").join("provider-keys.json"))
        .expect("manifest");
    assert!(manifest.contains(&key_name));
    assert!(
        !manifest.contains("sk-secret-value"),
        "the key value must never be written to a file: {manifest}"
    );

    // The value went to the OS vault instead.
    let stored = vault
        .load(&vault_name)
        .expect("the key must be in the vault");
    assert_eq!(stored.expose(), "sk-secret-value");
    let _ = vault.delete(&vault_name);

    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&workspace);
    let _ = std::fs::remove_dir_all(&target);
}

#[test]
fn a_failed_import_leaves_nothing_behind() {
    let home = temp_root("rollback-home");
    let workspace = temp_root("rollback-workspace");
    let target = temp_root("rollback-target");

    let paths = XeloxyPaths::new(&target);
    paths.ensure().expect("ensure");
    let engine = MigrationEngine::new(paths.clone(), SourceDetector::new(&home, &workspace));

    let good = target.join("skills").join("good").join("SKILL.md");
    // A file where a directory is expected: writing below it cannot work.
    let blocked = target.join("skills").join("blocked");
    std::fs::create_dir_all(blocked.parent().expect("parent")).expect("parent dir");
    std::fs::write(&blocked, "not a directory").expect("blocked file");

    let mut plan = MigrationPlan::new(MigrationSource::OpenCode);
    plan.items.push(MigrationItem {
        kind: ItemKind::Skill,
        source_path: home.join("a"),
        target_path: good.clone(),
        payload: MigrationPayload::Text {
            content: "first".to_string(),
        },
        label: "first".to_string(),
    });
    plan.items.push(MigrationItem {
        kind: ItemKind::Skill,
        source_path: home.join("b"),
        target_path: blocked.join("SKILL.md"),
        payload: MigrationPayload::Text {
            content: "second".to_string(),
        },
        label: "second".to_string(),
    });

    let err = engine.apply(&plan, false).expect_err("the apply must fail");
    assert!(err.to_string().contains("removed"));

    assert!(
        !good.exists(),
        "the file written before the failure must be removed again"
    );

    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&workspace);
    let _ = std::fs::remove_dir_all(&target);
}

#[test]
fn the_plan_fingerprint_changes_when_the_source_changes() {
    let home = temp_root("finger-home");
    let workspace = temp_root("finger-workspace");
    let target = temp_root("finger-target");

    let source_root = home.join(".config").join("opencode");
    fake_opencode_setup(&source_root);

    let paths = XeloxyPaths::new(&target);
    paths.ensure().expect("ensure");
    let engine = MigrationEngine::new(paths.clone(), SourceDetector::new(&home, &workspace));

    let first = engine
        .plan(MigrationSource::OpenCode, Some(&source_root))
        .expect("plan")
        .fingerprint();

    std::fs::write(source_root.join("AGENTS.md"), "Always run tests, twice.").expect("rules");
    let second = engine
        .plan(MigrationSource::OpenCode, Some(&source_root))
        .expect("plan")
        .fingerprint();

    assert_ne!(
        first, second,
        "a changed source must change the fingerprint"
    );

    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&workspace);
    let _ = std::fs::remove_dir_all(&target);
}

#[test]
fn a_jsonc_config_is_read() {
    let home = temp_root("jsonc-home");
    let workspace = temp_root("jsonc-workspace");
    let target = temp_root("jsonc-target");

    let source_root = home.join(".config").join("opencode");
    write(
        &source_root.join("opencode.jsonc"),
        r#"{
            // the drive server
            "mcpServers": {
                "drive": { "command": "npx", "args": ["drive-mcp"] },
            },
        }"#,
    );

    let paths = XeloxyPaths::new(&target);
    paths.ensure().expect("ensure");
    let engine = MigrationEngine::new(paths.clone(), SourceDetector::new(&home, &workspace));

    let plan = engine
        .plan(MigrationSource::OpenCode, Some(&source_root))
        .expect("plan");
    assert!(
        plan.items
            .iter()
            .any(|item| item.kind == ItemKind::McpServer),
        "a JSONC config must be read: {:?}",
        plan.warnings
    );

    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&workspace);
    let _ = std::fs::remove_dir_all(&target);
}

#[test]
fn cursor_rules_in_a_directory_are_collected() {
    let home = temp_root("mdc-home");
    let workspace = temp_root("mdc-workspace");
    let target = temp_root("mdc-target");

    let source_root = home.join(".cursor");
    write(&source_root.join(".cursorrules"), "Use tabs.");
    write(
        &source_root.join("rules").join("style.mdc"),
        "---\ndescription: house style\n---\n\nUse two spaces.\n",
    );
    write(&source_root.join("rules").join("notes.txt"), "not a rule");

    let paths = XeloxyPaths::new(&target);
    paths.ensure().expect("ensure");
    let engine = MigrationEngine::new(paths.clone(), SourceDetector::new(&home, &workspace));

    let plan = engine
        .plan(MigrationSource::Cursor, Some(&source_root))
        .expect("plan");
    let rules: Vec<&MigrationItem> = plan
        .items
        .iter()
        .filter(|item| item.kind == ItemKind::Rule)
        .collect();
    assert_eq!(rules.len(), 2, "both rule files must be collected");
    assert!(rules
        .iter()
        .all(|item| item.source_path.extension().and_then(|e| e.to_str()) != Some("txt")));

    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&workspace);
    let _ = std::fs::remove_dir_all(&target);
}

#[test]
fn the_support_matrix_covers_every_source() {
    let matrix = support_matrix();
    assert_eq!(matrix.len(), MigrationSource::all().len());
    for entry in &matrix {
        assert!(
            !entry.omissions.is_empty(),
            "{:?} must say what it does not import",
            entry.source
        );
    }
    let cursor = matrix
        .iter()
        .find(|entry| entry.source == MigrationSource::Cursor)
        .expect("cursor");
    assert_eq!(cursor.provider_keys, SupportLevel::Unsupported);
}

/// Run a future to completion without pulling in an async test runtime.
fn futures_block_on<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(future)
}
