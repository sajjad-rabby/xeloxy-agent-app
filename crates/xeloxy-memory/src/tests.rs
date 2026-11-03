//! Memory engine tests.

use std::path::PathBuf;

use serde_json::json;
use xeloxy_core::XeloxyPaths;

use crate::bm25::{Bm25Index, IndexedDoc};
use crate::decay::decay_confidence;
use crate::graph::KnowledgeGraph;
use crate::hooks::{HookEvent, HookRunner, ALL_HOOKS};
use crate::skills::{SkillSynthesizer, WorkflowSummary};
use crate::store::MemoryStore;
use crate::wiki::WikiDocument;

fn temp_root(tag: &str) -> PathBuf {
    let unique = format!(
        "xeloxy-memory-{tag}-{}-{}",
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
fn bm25_ranks_the_relevant_document_first() {
    let mut index = Bm25Index::new();
    index.insert(IndexedDoc {
        id: "a".into(),
        title: "Rust async runtime".into(),
        body: "tokio tasks and channels".into(),
    });
    index.insert(IndexedDoc {
        id: "b".into(),
        title: "Cooking recipes".into(),
        body: "pasta and tomato sauce".into(),
    });

    let results = index.search("tokio channels", 5);
    assert!(!results.is_empty());
    assert_eq!(results[0].id, "a");
    assert!(results[0].score > 0.0);
}

#[test]
fn bm25_removes_documents() {
    let mut index = Bm25Index::new();
    index.insert(IndexedDoc {
        id: "a".into(),
        title: "One".into(),
        body: "body".into(),
    });
    assert!(index.remove("a"));
    assert!(!index.remove("a"));
    assert!(index.is_empty());
}

#[test]
fn confidence_decays_over_time() {
    let fresh = decay_confidence(1.0, 0.0, 30.0);
    assert!((fresh - 1.0).abs() < 0.001);

    let half = decay_confidence(1.0, 30.0 * 24.0, 30.0);
    assert!(
        (half - 0.5).abs() < 0.01,
        "half life should halve confidence"
    );

    let old = decay_confidence(1.0, 30.0 * 24.0 * 4.0, 30.0);
    assert!(old < half);
    assert!(old >= 0.0);
}

#[test]
fn wiki_documents_round_trip() {
    let document = WikiDocument::new("Test entry", "Some body text", 0.8);
    let markdown = document.to_markdown();
    let parsed = WikiDocument::parse(&markdown).expect("parse");
    assert_eq!(parsed.title, "Test entry");
    assert_eq!(parsed.body, "Some body text");
    assert!((parsed.confidence - 0.8).abs() < 0.01);
}

#[tokio::test]
async fn store_writes_searches_and_lists() {
    let root = temp_root("store");
    let paths = XeloxyPaths::new(&root);
    paths.ensure().expect("ensure");
    let store = MemoryStore::new(&paths);

    store
        .write_wiki("Rust Tokio", "tokio tasks channels async runtime", 0.9)
        .await
        .expect("write");
    store
        .write_wiki("Pasta", "tomato sauce basil", 0.6)
        .await
        .expect("write");

    let hits = store.search("tokio channels", 5).await.expect("search");
    assert!(!hits.is_empty());
    assert!(hits[0].title.contains("Tokio"));

    let entries = store.list_wiki().await.expect("list");
    assert_eq!(entries.len(), 2);

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn hooks_store_state_for_the_right_events() {
    let root = temp_root("hooks");
    let paths = XeloxyPaths::new(&root);
    paths.ensure().expect("ensure");
    let store = MemoryStore::new(&paths);
    let runner = HookRunner::new(store);

    let outcome = runner
        .dispatch(
            HookEvent::UserPromptSubmit,
            json!({"prompt": "remember the deploy key"}),
        )
        .await
        .expect("dispatch");
    assert!(outcome.mutated);
    assert_eq!(outcome.hook, "user-prompt-submit");

    let passive = runner
        .dispatch(HookEvent::Notification, json!({"message": "hi"}))
        .await
        .expect("dispatch");
    assert!(!passive.mutated);

    assert_eq!(ALL_HOOKS.len(), 12);

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn knowledge_graph_merges_duplicates() {
    let mut graph = KnowledgeGraph::new();
    graph.upsert_entity("Rust", "language");
    graph.upsert_entity("Rust", "language");
    graph.upsert_entity("Tokio", "library");

    assert_eq!(graph.entities.len(), 2);
    let rust = graph.find("rust");
    assert_eq!(rust.len(), 1);
    assert_eq!(rust[0].mentions, 2);

    graph.relate("Rust", "Tokio", "uses");
    assert_eq!(graph.neighbours("rust").len(), 1);

    let removed = graph.consolidate();
    assert_eq!(removed, 0);
    assert_eq!(graph.entities.len(), 2);
}

#[test]
fn skill_synthesis_produces_frontmatter_and_steps() {
    let workflow = WorkflowSummary::new("Deploy the API")
        .with_step("run tests")
        .with_step("build release")
        .with_tool("cargo")
        .with_note("Requires the release token");

    let markdown = SkillSynthesizer::synthesize(&workflow);
    assert!(markdown.starts_with("---\n"));
    assert!(markdown.contains("name: deploy-the-api"));
    assert!(markdown.contains("description: Requires the release token"));
    assert!(markdown.contains("1. run tests"));
    assert!(markdown.contains("2. build release"));
    assert!(markdown.contains("- cargo"));
}
