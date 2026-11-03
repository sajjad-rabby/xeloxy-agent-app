//! The memory store: wiki files, BM25 index and knowledge graph.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use xeloxy_core::{Result, XeloxyError, XeloxyPaths};

use crate::bm25::{Bm25Index, IndexedDoc};
use crate::decay::decay_default;
use crate::graph::KnowledgeGraph;
use crate::wiki::WikiDocument;

/// A wiki entry as listed by the store.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WikiEntry {
    pub title: String,
    pub path: String,
    pub confidence: f32,
    pub updated_at_ms: u64,
}

/// A search result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchHit {
    pub title: String,
    pub path: String,
    pub score: f64,
    pub snippet: String,
    pub confidence: f32,
}

/// File backed memory store.
#[derive(Debug, Clone)]
pub struct MemoryStore {
    wiki_dir: PathBuf,
    index_path: PathBuf,
    graph_path: PathBuf,
}

impl MemoryStore {
    pub fn new(paths: &XeloxyPaths) -> Self {
        Self {
            wiki_dir: paths.wiki_dir(),
            index_path: paths.memory_index_file(),
            graph_path: paths.memory_dir().join("graph.json"),
        }
    }

    pub fn from_root(root: &Path) -> Self {
        Self {
            wiki_dir: root.join("memory").join("wiki"),
            index_path: root.join("memory").join("index.json"),
            graph_path: root.join("memory").join("graph.json"),
        }
    }

    pub fn wiki_dir(&self) -> &Path {
        &self.wiki_dir
    }

    /// Write (or replace) a wiki page and return its path.
    pub async fn write_wiki(&self, title: &str, body: &str, confidence: f32) -> Result<PathBuf> {
        std::fs::create_dir_all(&self.wiki_dir).map_err(|e| XeloxyError::io(&self.wiki_dir, e))?;

        let slug = xeloxy_core::slugify(title);
        let path = self.wiki_dir.join(format!("{slug}.md"));

        let mut document = WikiDocument::new(title, body, confidence);
        if let Ok(existing) = std::fs::read_to_string(&path) {
            if let Some(previous) = WikiDocument::parse(&existing) {
                document.created_at_ms = previous.created_at_ms;
                document.tags = previous.tags;
            }
        }

        std::fs::write(&path, document.to_markdown()).map_err(|e| XeloxyError::io(&path, e))?;
        self.reindex()?;
        Ok(path)
    }

    /// Read one wiki page by title.
    pub async fn read_wiki(&self, title: &str) -> Result<String> {
        let path = self
            .wiki_dir
            .join(format!("{}.md", xeloxy_core::slugify(title)));
        std::fs::read_to_string(&path).map_err(|e| XeloxyError::io(&path, e))
    }

    /// List every wiki page.
    pub async fn list_wiki(&self) -> Result<Vec<WikiEntry>> {
        let mut entries = Vec::new();
        let Ok(dir) = std::fs::read_dir(&self.wiki_dir) else {
            return Ok(entries);
        };
        for item in dir.flatten() {
            let path = item.path();
            if path.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let document = WikiDocument::parse(&text);
            entries.push(WikiEntry {
                title: document
                    .as_ref()
                    .map(|d| d.title.clone())
                    .unwrap_or_else(|| {
                        path.file_stem()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_string()
                    }),
                path: path.to_string_lossy().to_string(),
                confidence: document.as_ref().map(|d| d.confidence).unwrap_or(0.5),
                updated_at_ms: document.as_ref().map(|d| d.updated_at_ms).unwrap_or(0),
            });
        }
        entries.sort_by(|a, b| a.title.cmp(&b.title));
        Ok(entries)
    }

    /// Rebuild the BM25 index from the wiki directory.
    pub fn reindex(&self) -> Result<Bm25Index> {
        let mut index = Bm25Index::new();
        if let Ok(dir) = std::fs::read_dir(&self.wiki_dir) {
            for item in dir.flatten() {
                let path = item.path();
                if path.extension().and_then(|e| e.to_str()) != Some("md") {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&path) else {
                    continue;
                };
                let document = WikiDocument::parse(&text);
                let (title, body) = match document {
                    Some(doc) => (doc.title, doc.body),
                    None => (
                        path.file_stem()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_string(),
                        text,
                    ),
                };
                index.insert(IndexedDoc {
                    id: path.to_string_lossy().to_string(),
                    title,
                    body,
                });
            }
        }
        self.save_index(&index)?;
        Ok(index)
    }

    /// Load the persisted index, rebuilding it when missing.
    pub fn load_index(&self) -> Result<Bm25Index> {
        if self.index_path.exists() {
            let raw = std::fs::read_to_string(&self.index_path)
                .map_err(|e| XeloxyError::io(&self.index_path, e))?;
            if let Ok(index) = serde_json::from_str::<Bm25Index>(&raw) {
                return Ok(index);
            }
        }
        self.reindex()
    }

    fn save_index(&self, index: &Bm25Index) -> Result<()> {
        if let Some(parent) = self.index_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| XeloxyError::io(parent, e))?;
        }
        let raw = serde_json::to_string(index)?;
        std::fs::write(&self.index_path, raw).map_err(|e| XeloxyError::io(&self.index_path, e))
    }

    /// Search the wiki with BM25.
    pub async fn search(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>> {
        let index = self.load_index()?;
        let mut hits = Vec::new();
        for scored in index.search(query, limit) {
            let Ok(text) = std::fs::read_to_string(&scored.id) else {
                continue;
            };
            let document = WikiDocument::parse(&text);
            let title = document
                .as_ref()
                .map(|d| d.title.clone())
                .unwrap_or_else(|| scored.id.clone());
            let body = document
                .as_ref()
                .map(|d| d.body.clone())
                .unwrap_or_else(|| text.clone());
            let confidence = document.as_ref().map(|d| d.confidence).unwrap_or(0.5);
            hits.push(SearchHit {
                title,
                path: scored.id.clone(),
                score: scored.score,
                snippet: xeloxy_core::truncate(&body, 220),
                confidence: decay_default(confidence, 0.0),
            });
        }
        Ok(hits)
    }

    /// The knowledge graph.
    pub fn graph(&self) -> Result<KnowledgeGraph> {
        KnowledgeGraph::load(&self.graph_path)
    }

    /// Save the knowledge graph.
    pub fn save_graph(&self, graph: &KnowledgeGraph) -> Result<()> {
        graph.save(&self.graph_path)
    }

    /// Merge duplicate entities and drop dangling relations.
    pub async fn consolidate(&self) -> Result<usize> {
        let mut graph = self.graph()?;
        let removed = graph.consolidate();
        self.save_graph(&graph)?;
        Ok(removed)
    }
}
