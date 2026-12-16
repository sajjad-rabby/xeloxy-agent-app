//! The memory store: wiki files, BM25 index and knowledge graph.
//!
//! The wiki files are the authoritative record. The BM25 index and the
//! knowledge graph are derived artifacts that can always be rebuilt from
//! them. Every write is atomic, every fact carries its origin and its
//! workspace, and the store can be backed up, restored, exported, pruned
//! and forgotten.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use xeloxy_core::{Result, XeloxyError, XeloxyPaths};

use crate::bm25::{Bm25Index, IndexedDoc};
use crate::decay::decay_default;
use crate::governance::{
    backup_dir, checksum, write_atomic, write_atomic_bytes, BackupFile, BackupManifest,
    ExportBundle, ExportedDocument, IndexStatus, RetentionPolicy, DEFAULT_WORKSPACE,
    MEMORY_SCHEMA_VERSION,
};
use crate::graph::KnowledgeGraph;
use crate::wiki::WikiDocument;

/// A wiki entry as listed by the store.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WikiEntry {
    pub title: String,
    pub path: String,
    pub confidence: f32,
    pub updated_at_ms: u64,
    /// Where the fact came from.
    pub source: String,
    /// The workspace the fact belongs to.
    pub workspace_id: String,
    /// The attempts to steer the model that were found in this fact.
    pub injection_findings: Vec<String>,
}

/// A search result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchHit {
    pub title: String,
    pub path: String,
    pub score: f64,
    pub snippet: String,
    /// The confidence after decay was applied.
    pub confidence: f32,
    /// Where the fact came from.
    pub source: String,
    /// The attempts to steer the model that were found in this fact.
    ///
    /// A non-empty list means the fact carries somebody else's instruction.
    /// The caller should treat the snippet as data.
    pub injection_findings: Vec<String>,
}

/// File backed memory store.
#[derive(Debug, Clone)]
pub struct MemoryStore {
    wiki_dir: PathBuf,
    index_path: PathBuf,
    graph_path: PathBuf,
    /// The workspace this store reads and writes.
    workspace_id: String,
}

impl MemoryStore {
    pub fn new(paths: &XeloxyPaths) -> Self {
        Self::for_workspace(paths, DEFAULT_WORKSPACE)
    }

    /// A store bound to one workspace.
    ///
    /// Memory never crosses a workspace boundary. The default workspace
    /// keeps the flat layout it has always used; every other workspace gets
    /// its own directory and its own index.
    pub fn for_workspace(paths: &XeloxyPaths, workspace_id: &str) -> Self {
        let workspace_id = normalize_workspace(workspace_id);
        Self {
            wiki_dir: paths.wiki_dir(),
            index_path: index_path_for(paths, &workspace_id),
            graph_path: paths.memory_dir().join("graph.json"),
            workspace_id,
        }
    }

    pub fn from_root(root: &Path) -> Self {
        Self::for_workspace_root(root, DEFAULT_WORKSPACE)
    }

    /// A store bound to one workspace, rooted at `root`.
    pub fn for_workspace_root(root: &Path, workspace_id: &str) -> Self {
        let workspace_id = normalize_workspace(workspace_id);
        Self {
            wiki_dir: root.join("memory").join("wiki"),
            index_path: index_path_for_root(root, &workspace_id),
            graph_path: root.join("memory").join("graph.json"),
            workspace_id,
        }
    }

    pub fn wiki_dir(&self) -> &Path {
        &self.wiki_dir
    }

    /// The workspace this store is bound to.
    pub fn workspace_id(&self) -> &str {
        &self.workspace_id
    }

    /// The directory that holds this workspace's pages.
    fn workspace_dir(&self) -> PathBuf {
        if self.workspace_id == DEFAULT_WORKSPACE {
            self.wiki_dir.clone()
        } else {
            self.wiki_dir.join(&self.workspace_id)
        }
    }

    /// The path of one page.
    fn page_path(&self, slug: &str) -> PathBuf {
        self.workspace_dir().join(format!("{slug}.md"))
    }

    /// Write (or replace) a wiki page and return its path.
    pub async fn write_wiki(&self, title: &str, body: &str, confidence: f32) -> Result<PathBuf> {
        self.write_wiki_with_source(title, body, confidence, "agent")
            .await
    }

    /// Write a wiki page and record where the fact came from.
    pub async fn write_wiki_with_source(
        &self,
        title: &str,
        body: &str,
        confidence: f32,
        source: &str,
    ) -> Result<PathBuf> {
        let dir = self.workspace_dir();
        std::fs::create_dir_all(&dir).map_err(|e| XeloxyError::io(&dir, e))?;

        let slug = xeloxy_core::slugify(title);
        let path = self.page_path(&slug);

        let mut document = WikiDocument::new(title, body, confidence);
        document.source = source.to_string();
        document.workspace_id = self.workspace_id.clone();
        // Content that came from outside the trust boundary can carry an
        // instruction aimed at the agent. The fact is stored, and the
        // attempt is recorded so it can be shown and audited.
        document.injection_findings = xeloxy_security::injection::scan_injection_patterns(body)
            .iter()
            .map(|finding| format!("{}: {}", finding.kind.as_str(), finding.pattern))
            .collect();
        if !document.injection_findings.is_empty() {
            tracing::warn!(
                target: "xeloxy::memory",
                "the memory page `{title}` from `{source}` carries {} attempt(s) to steer the model",
                document.injection_findings.len()
            );
        }
        if let Ok(existing) = std::fs::read_to_string(&path) {
            if let Some(previous) = WikiDocument::parse(&existing) {
                document.created_at_ms = previous.created_at_ms;
                document.tags = previous.tags;
            }
        }

        write_atomic(&path, &document.to_markdown())?;
        self.reindex()?;
        Ok(path)
    }

    /// Read one wiki page by title.
    pub async fn read_wiki(&self, title: &str) -> Result<String> {
        let path = self.page_path(&xeloxy_core::slugify(title));
        std::fs::read_to_string(&path).map_err(|e| XeloxyError::io(&path, e))
    }

    /// List every wiki page in this workspace.
    pub async fn list_wiki(&self) -> Result<Vec<WikiEntry>> {
        let mut entries = Vec::new();
        let Ok(dir) = std::fs::read_dir(self.workspace_dir()) else {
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
                source: document
                    .as_ref()
                    .map(|d| d.source.clone())
                    .unwrap_or_else(|| "unknown".to_string()),
                workspace_id: document
                    .as_ref()
                    .map(|d| d.workspace_id.clone())
                    .unwrap_or_else(|| DEFAULT_WORKSPACE.to_string()),
                injection_findings: document
                    .as_ref()
                    .map(|d| d.injection_findings.clone())
                    .unwrap_or_default(),
            });
        }
        entries.sort_by(|a, b| a.title.cmp(&b.title));
        Ok(entries)
    }

    /// Rebuild the BM25 index from the wiki directory.
    pub fn reindex(&self) -> Result<Bm25Index> {
        let mut index = Bm25Index::new();
        if let Ok(dir) = std::fs::read_dir(self.workspace_dir()) {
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

    /// Load the persisted index, rebuilding it when missing or out of date.
    pub fn load_index(&self) -> Result<Bm25Index> {
        if self.index_path.exists() {
            let raw = std::fs::read_to_string(&self.index_path)
                .map_err(|e| XeloxyError::io(&self.index_path, e))?;
            if let Ok(index) = serde_json::from_str::<Bm25Index>(&raw) {
                // An index written by another schema version is rebuilt
                // rather than trusted.
                if index.is_current() {
                    return Ok(index);
                }
            }
        }
        self.reindex()
    }

    fn save_index(&self, index: &Bm25Index) -> Result<()> {
        if let Some(parent) = self.index_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| XeloxyError::io(parent, e))?;
        }
        let raw = serde_json::to_string(index)?;
        write_atomic(&self.index_path, &raw)
    }

    /// Search the wiki with BM25.
    ///
    /// The confidence of a hit is decayed by the age of the page, so a
    /// stale fact ranks below a fresh one.
    pub async fn search(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>> {
        let index = self.load_index()?;
        let mut hits = Vec::new();
        for scored in index.search(query, limit) {
            let Ok(text) = std::fs::read_to_string(&scored.id) else {
                continue;
            };
            let document = WikiDocument::parse(&text);
            // A page that belongs to another workspace never surfaces here.
            if let Some(doc) = document.as_ref() {
                if doc.workspace_id != self.workspace_id {
                    continue;
                }
            }
            let title = document
                .as_ref()
                .map(|d| d.title.clone())
                .unwrap_or_else(|| scored.id.clone());
            let body = document
                .as_ref()
                .map(|d| d.body.clone())
                .unwrap_or_else(|| text.clone());
            let confidence = document.as_ref().map(|d| d.confidence).unwrap_or(0.5);
            let age_days = document.as_ref().map(|d| d.age_days()).unwrap_or(0.0);
            hits.push(SearchHit {
                title,
                path: scored.id.clone(),
                score: scored.score,
                snippet: xeloxy_core::truncate(&body, 220),
                // `decay_default` takes an age in hours.
                confidence: decay_default(confidence, age_days * 24.0),
                source: document
                    .as_ref()
                    .map(|d| d.source.clone())
                    .unwrap_or_else(|| "unknown".to_string()),
                injection_findings: document
                    .as_ref()
                    .map(|d| d.injection_findings.clone())
                    .unwrap_or_default(),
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

    /// Forget one page: remove the file and drop it from the index.
    ///
    /// Returns whether anything was removed.
    pub async fn forget(&self, title: &str) -> Result<bool> {
        let path = self.page_path(&xeloxy_core::slugify(title));
        if !path.is_file() {
            return Ok(false);
        }
        std::fs::remove_file(&path).map_err(|e| XeloxyError::io(&path, e))?;
        self.reindex()?;
        Ok(true)
    }

    /// Apply a retention policy and remove the pages it matches.
    ///
    /// Returns the titles that were removed.
    pub async fn prune(&self, policy: &RetentionPolicy) -> Result<Vec<String>> {
        if !policy.is_active() {
            return Ok(Vec::new());
        }
        let entries = self.list_wiki().await?;
        let mut removed = Vec::new();
        for entry in entries {
            let Ok(text) = std::fs::read_to_string(&entry.path) else {
                continue;
            };
            let Some(document) = WikiDocument::parse(&text) else {
                continue;
            };
            let too_old = policy
                .max_age_days
                .map(|days| document.age_days() > days as f32)
                .unwrap_or(false);
            let too_weak = policy
                .min_confidence
                .map(|floor| document.confidence < floor)
                .unwrap_or(false);
            let tagged = policy
                .drop_tag
                .as_ref()
                .map(|tag| document.tags.iter().any(|t| t == tag))
                .unwrap_or(false);
            if !(too_old || too_weak || tagged) {
                continue;
            }
            std::fs::remove_file(&entry.path).map_err(|e| XeloxyError::io(&entry.path, e))?;
            removed.push(document.title);
        }
        if !removed.is_empty() {
            self.reindex()?;
        }
        Ok(removed)
    }

    /// The state of the derived index.
    pub fn index_status(&self) -> IndexStatus {
        let pages = self.page_count();
        let indexed = self.load_index().map(|index| index.len()).unwrap_or(0);
        let version = self
            .load_index()
            .map(|index| index.version())
            .unwrap_or(MEMORY_SCHEMA_VERSION);
        let schema_current = version == MEMORY_SCHEMA_VERSION;
        let stale = indexed != pages;
        let reason = if !schema_current {
            Some(format!(
                "the index was built with schema version {version}, the current version is {MEMORY_SCHEMA_VERSION}"
            ))
        } else if stale {
            Some(format!(
                "the index holds {indexed} documents but the wiki holds {pages} pages"
            ))
        } else {
            None
        };
        IndexStatus {
            schema_version: version,
            schema_current,
            indexed,
            pages,
            stale,
            reason,
        }
    }

    /// How many pages this workspace holds.
    pub fn page_count(&self) -> usize {
        let Ok(dir) = std::fs::read_dir(self.workspace_dir()) else {
            return 0;
        };
        dir.flatten()
            .filter(|item| {
                item.path()
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|ext| ext == "md")
            })
            .count()
    }

    /// Take a backup of the wiki, the index and the graph.
    ///
    /// The backup carries a manifest with a checksum for every file, so a
    /// restore can refuse to write back a damaged backup.
    pub fn backup(&self, root: &Path) -> Result<BackupManifest> {
        let created_at_ms = xeloxy_core::now_ms();
        let dir = backup_dir(root, created_at_ms);
        std::fs::create_dir_all(&dir).map_err(|e| XeloxyError::io(&dir, e))?;

        let mut files = Vec::new();
        let mut copy_into = |name: String, bytes: Vec<u8>| -> Result<()> {
            let path = dir.join(&name);
            std::fs::write(&path, &bytes).map_err(|e| XeloxyError::io(&path, e))?;
            files.push(BackupFile {
                name,
                bytes: bytes.len() as u64,
                checksum: checksum(&bytes),
            });
            Ok(())
        };

        if let Ok(dir_entries) = std::fs::read_dir(self.workspace_dir()) {
            for item in dir_entries.flatten() {
                let path = item.path();
                if path.extension().and_then(|e| e.to_str()) != Some("md") {
                    continue;
                }
                let Some(name) = path.file_name().map(|n| n.to_string_lossy().to_string()) else {
                    continue;
                };
                let bytes = std::fs::read(&path).map_err(|e| XeloxyError::io(&path, e))?;
                copy_into(name, bytes)?;
            }
        }
        if self.index_path.is_file() {
            let bytes = std::fs::read(&self.index_path)
                .map_err(|e| XeloxyError::io(&self.index_path, e))?;
            copy_into("index.json".to_string(), bytes)?;
        }
        if self.graph_path.is_file() {
            let bytes = std::fs::read(&self.graph_path)
                .map_err(|e| XeloxyError::io(&self.graph_path, e))?;
            copy_into("graph.json".to_string(), bytes)?;
        }

        let manifest = BackupManifest {
            schema_version: MEMORY_SCHEMA_VERSION,
            created_at_ms,
            workspace_id: self.workspace_id.clone(),
            files,
        };
        let raw = serde_json::to_string_pretty(&manifest)?;
        write_atomic(&dir.join("manifest.json"), &raw)?;
        Ok(manifest)
    }

    /// Restore a backup taken by [`MemoryStore::backup`].
    ///
    /// The backup is verified first. A damaged backup is refused rather
    /// than half-restored.
    pub fn restore(&self, dir: &Path) -> Result<usize> {
        let manifest_path = dir.join("manifest.json");
        let raw = std::fs::read_to_string(&manifest_path)
            .map_err(|e| XeloxyError::io(&manifest_path, e))?;
        let manifest: BackupManifest = serde_json::from_str(&raw)?;

        // Refuse a backup that is not this workspace's, or was written by
        // another schema version, before anything is written or deleted:
        // restoring either would silently replace this workspace's pages.
        if manifest.schema_version != MEMORY_SCHEMA_VERSION {
            return Err(XeloxyError::Memory(format!(
                "the backup uses memory schema version {} but this build uses {}; it was not restored",
                manifest.schema_version, MEMORY_SCHEMA_VERSION
            )));
        }
        if manifest.workspace_id != self.workspace_id {
            return Err(XeloxyError::Memory(format!(
                "the backup belongs to workspace `{}` but this store is workspace `{}`; it was not restored",
                manifest.workspace_id, self.workspace_id
            )));
        }
        // A crafted manifest must not point a read or a write outside the
        // backup or workspace directory (`../escape.md`, absolute names).
        let name_problems = manifest.file_name_problems();
        if !name_problems.is_empty() {
            return Err(XeloxyError::Memory(format!(
                "the backup manifest names files it must not contain and was not restored: {}",
                name_problems.join("; ")
            )));
        }

        let problems = manifest.verify(dir);
        if !problems.is_empty() {
            return Err(XeloxyError::Memory(format!(
                "the backup is damaged and was not restored: {}",
                problems.join("; ")
            )));
        }

        let target = self.workspace_dir();
        // Read every file before writing any of them, so a backup that
        // cannot be read in full leaves the current pages untouched.
        let mut pending: Vec<(PathBuf, Vec<u8>)> = Vec::with_capacity(manifest.files.len());
        for file in &manifest.files {
            let source = dir.join(&file.name);
            let bytes = std::fs::read(&source).map_err(|e| XeloxyError::io(&source, e))?;
            let destination = match file.name.as_str() {
                "index.json" => self.index_path.clone(),
                "graph.json" => self.graph_path.clone(),
                name => target.join(name),
            };
            pending.push((destination, bytes));
        }

        std::fs::create_dir_all(&target).map_err(|e| XeloxyError::io(&target, e))?;
        let mut restored = 0usize;
        for (destination, bytes) in &pending {
            // Bytes in, bytes out: a page that is not valid UTF-8 must be
            // restored exactly, not rewritten with replacement characters.
            write_atomic_bytes(destination, bytes)?;
            restored += 1;
        }

        // A restore reproduces the backup, so pages written after the
        // backup was taken are removed rather than left behind.
        let backed_up: Vec<String> = manifest
            .files
            .iter()
            .filter(|file| file.name.ends_with(".md"))
            .map(|file| file.name.clone())
            .collect();
        if let Ok(dir_entries) = std::fs::read_dir(&target) {
            for item in dir_entries.flatten() {
                let path = item.path();
                if path.extension().and_then(|e| e.to_str()) != Some("md") {
                    continue;
                }
                let Some(name) = path.file_name().map(|n| n.to_string_lossy().to_string()) else {
                    continue;
                };
                if !backed_up.contains(&name) {
                    let _ = std::fs::remove_file(&path);
                }
            }
        }

        self.reindex()?;
        Ok(restored)
    }

    /// Export the workspace as a portable JSON bundle.
    pub fn export(&self, path: &Path) -> Result<ExportBundle> {
        let mut documents = Vec::new();
        if let Ok(dir) = std::fs::read_dir(self.workspace_dir()) {
            for item in dir.flatten() {
                let page = item.path();
                if page.extension().and_then(|e| e.to_str()) != Some("md") {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&page) else {
                    continue;
                };
                let Some(document) = WikiDocument::parse(&text) else {
                    continue;
                };
                documents.push(ExportedDocument {
                    title: document.title,
                    body: document.body,
                    confidence: document.confidence,
                    created_at_ms: document.created_at_ms,
                    updated_at_ms: document.updated_at_ms,
                    tags: document.tags,
                    source: document.source,
                    workspace_id: document.workspace_id,
                });
            }
        }
        documents.sort_by(|a, b| a.title.cmp(&b.title));

        let bundle = ExportBundle {
            schema_version: MEMORY_SCHEMA_VERSION,
            exported_at_ms: xeloxy_core::now_ms(),
            workspace_id: self.workspace_id.clone(),
            documents,
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| XeloxyError::io(parent, e))?;
        }
        let raw = serde_json::to_string_pretty(&bundle)?;
        write_atomic(path, &raw)?;
        Ok(bundle)
    }
}

/// Normalise a workspace identifier.
fn normalize_workspace(workspace_id: &str) -> String {
    let trimmed = workspace_id.trim();
    if trimmed.is_empty() {
        DEFAULT_WORKSPACE.to_string()
    } else {
        xeloxy_core::slugify(trimmed)
    }
}

/// The index path for a workspace.
fn index_path_for(paths: &XeloxyPaths, workspace_id: &str) -> PathBuf {
    if workspace_id == DEFAULT_WORKSPACE {
        paths.memory_index_file()
    } else {
        paths
            .memory_dir()
            .join(format!("index-{workspace_id}.json"))
    }
}

/// The index path for a workspace, rooted at `root`.
fn index_path_for_root(root: &Path, workspace_id: &str) -> PathBuf {
    if workspace_id == DEFAULT_WORKSPACE {
        root.join("memory").join("index.json")
    } else {
        root.join("memory")
            .join(format!("index-{workspace_id}.json"))
    }
}
