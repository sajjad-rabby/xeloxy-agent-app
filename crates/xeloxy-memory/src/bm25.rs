//! Pure Rust BM25 ranking over the memory wiki.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// A document in the BM25 index.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IndexedDoc {
    pub id: String,
    pub title: String,
    pub body: String,
}

/// A document with its BM25 score.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScoredDoc {
    pub id: String,
    pub score: f64,
}

/// BM25 index with the standard Okapi parameters.
///
/// The index is a derived artifact. The wiki files are authoritative and
/// the index can always be rebuilt from them, so a version mismatch means
/// "rebuild", never "the data is lost".
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bm25Index {
    /// The memory schema version this index was built with.
    #[serde(default)]
    version: u32,
    docs: Vec<IndexedDoc>,
    /// term -> (doc index -> term frequency)
    postings: HashMap<String, HashMap<usize, u32>>,
    doc_len: Vec<usize>,
    avg_len: f64,
    k1: f64,
    b: f64,
}

impl Default for Bm25Index {
    fn default() -> Self {
        Self::new()
    }
}

impl Bm25Index {
    pub fn new() -> Self {
        Self {
            version: crate::governance::MEMORY_SCHEMA_VERSION,
            docs: Vec::new(),
            postings: HashMap::new(),
            doc_len: Vec::new(),
            avg_len: 0.0,
            k1: 1.2,
            b: 0.75,
        }
    }

    /// The schema version the index was built with.
    pub fn version(&self) -> u32 {
        self.version
    }

    /// Whether the index was built with the current schema version.
    pub fn is_current(&self) -> bool {
        self.version == crate::governance::MEMORY_SCHEMA_VERSION
    }

    pub fn len(&self) -> usize {
        self.docs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }

    pub fn docs(&self) -> &[IndexedDoc] {
        &self.docs
    }

    /// Insert or replace a document.
    pub fn insert(&mut self, doc: IndexedDoc) {
        if let Some(position) = self.docs.iter().position(|d| d.id == doc.id) {
            self.remove_at(position);
        }
        let tokens = tokenize(&format!("{} {}", doc.title, doc.body));
        let index = self.docs.len();
        let mut counts: HashMap<String, u32> = HashMap::new();
        for token in &tokens {
            *counts.entry(token.clone()).or_insert(0) += 1;
        }
        for (term, count) in counts {
            self.postings.entry(term).or_default().insert(index, count);
        }
        self.doc_len.push(tokens.len());
        self.docs.push(doc);
        self.recompute_average();
    }

    /// Remove a document by id. Returns true when something was removed.
    pub fn remove(&mut self, id: &str) -> bool {
        match self.docs.iter().position(|d| d.id == id) {
            Some(position) => {
                self.remove_at(position);
                true
            }
            None => false,
        }
    }

    /// Rank documents against a query, best first.
    pub fn search(&self, query: &str, limit: usize) -> Vec<ScoredDoc> {
        let terms = tokenize(query);
        if terms.is_empty() || self.docs.is_empty() {
            return Vec::new();
        }

        let n = self.docs.len() as f64;
        let mut scores: Vec<f64> = vec![0.0; self.docs.len()];

        for term in &terms {
            let Some(posting) = self.postings.get(term) else {
                continue;
            };
            let df = posting.len() as f64;
            // BM25 IDF with the +1 smoothing that keeps scores positive.
            let idf = (((n - df + 0.5) / (df + 0.5)) + 1.0).ln();
            for (doc_index, tf) in posting {
                let tf = *tf as f64;
                let len = self.doc_len[*doc_index] as f64;
                let norm = tf + self.k1 * (1.0 - self.b + self.b * (len / self.avg_len.max(1.0)));
                scores[*doc_index] += idf * (tf * (self.k1 + 1.0)) / norm.max(f64::EPSILON);
            }
        }

        let mut ranked: Vec<ScoredDoc> = scores
            .iter()
            .enumerate()
            .filter(|(_, score)| **score > 0.0)
            .map(|(index, score)| ScoredDoc {
                id: self.docs[index].id.clone(),
                score: *score,
            })
            .collect();

        ranked.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        ranked.truncate(limit);
        ranked
    }

    fn remove_at(&mut self, position: usize) {
        self.docs.remove(position);
        self.doc_len.remove(position);
        for posting in self.postings.values_mut() {
            posting.remove(&position);
            let keys: Vec<usize> = posting.keys().copied().collect();
            for key in keys {
                if key > position {
                    if let Some(value) = posting.remove(&key) {
                        posting.insert(key - 1, value);
                    }
                }
            }
        }
        self.postings.retain(|_, posting| !posting.is_empty());
        self.recompute_average();
    }

    fn recompute_average(&mut self) {
        if self.doc_len.is_empty() {
            self.avg_len = 0.0;
        } else {
            self.avg_len = self.doc_len.iter().sum::<usize>() as f64 / self.doc_len.len() as f64;
        }
    }
}

/// Lowercase, split on non-alphanumerics, drop stop words and short tokens.
pub fn tokenize(text: &str) -> Vec<String> {
    const STOP_WORDS: &[&str] = &[
        "the", "a", "an", "and", "or", "but", "if", "then", "than", "that", "this", "these",
        "those", "is", "are", "was", "were", "be", "been", "being", "to", "of", "in", "on", "at",
        "for", "with", "as", "by", "from", "it", "its", "i", "you", "we", "they", "he", "she",
    ];
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|token| token.len() > 1 && !STOP_WORDS.contains(token))
        .map(str::to_string)
        .collect()
}
