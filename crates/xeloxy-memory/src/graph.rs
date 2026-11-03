//! Lightweight knowledge graph persisted as JSON.

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use xeloxy_core::{Result, XeloxyError};

/// A node in the knowledge graph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entity {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub mentions: u32,
}

/// A directed relation between two entities.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Relation {
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub weight: f32,
}

/// Entities and relations with JSON persistence.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct KnowledgeGraph {
    #[serde(default)]
    pub entities: Vec<Entity>,
    #[serde(default)]
    pub relations: Vec<Relation>,
}

impl KnowledgeGraph {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add or update an entity, counting mentions. Returns the entity id.
    pub fn upsert_entity(&mut self, name: &str, kind: &str) -> String {
        let id = xeloxy_core::slugify(name);
        if let Some(existing) = self.entities.iter_mut().find(|e| e.id == id) {
            existing.mentions += 1;
            if !kind.is_empty() {
                existing.kind = kind.to_string();
            }
            return id;
        }
        self.entities.push(Entity {
            id: id.clone(),
            name: name.to_string(),
            kind: kind.to_string(),
            mentions: 1,
        });
        id
    }

    /// Record a relation between two entities.
    pub fn relate(&mut self, from: &str, to: &str, kind: &str) {
        let from_id = xeloxy_core::slugify(from);
        let to_id = xeloxy_core::slugify(to);
        self.upsert_entity(from, "");
        self.upsert_entity(to, "");
        if let Some(existing) = self
            .relations
            .iter_mut()
            .find(|r| r.from == from_id && r.to == to_id && r.kind == kind)
        {
            existing.weight += 0.1;
            return;
        }
        self.relations.push(Relation {
            from: from_id,
            to: to_id,
            kind: kind.to_string(),
            weight: 1.0,
        });
    }

    /// Entities that mention the given term.
    pub fn find(&self, term: &str) -> Vec<&Entity> {
        let needle = term.to_lowercase();
        self.entities
            .iter()
            .filter(|e| e.name.to_lowercase().contains(&needle) || e.id.contains(&needle))
            .collect()
    }

    /// Neighbours of an entity.
    pub fn neighbours(&self, id: &str) -> Vec<&Relation> {
        self.relations
            .iter()
            .filter(|r| r.from == id || r.to == id)
            .collect()
    }

    /// Merge duplicate entities and drop dangling relations.
    pub fn consolidate(&mut self) -> usize {
        let mut merged: HashMap<String, Entity> = HashMap::new();
        let mut removed = 0usize;
        for entity in std::mem::take(&mut self.entities) {
            match merged.get_mut(&entity.id) {
                Some(existing) => {
                    existing.mentions += entity.mentions;
                    removed += 1;
                }
                None => {
                    merged.insert(entity.id.clone(), entity);
                }
            }
        }
        self.entities = merged.into_values().collect();
        self.entities.sort_by(|a, b| a.id.cmp(&b.id));

        let ids: Vec<String> = self.entities.iter().map(|e| e.id.clone()).collect();
        let before = self.relations.len();
        self.relations
            .retain(|r| ids.contains(&r.from) && ids.contains(&r.to));
        removed += before - self.relations.len();
        removed
    }

    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::new());
        }
        let raw = std::fs::read_to_string(path).map_err(|e| XeloxyError::io(path, e))?;
        if raw.trim().is_empty() {
            return Ok(Self::new());
        }
        serde_json::from_str(&raw)
            .map_err(|e| XeloxyError::Memory(format!("invalid knowledge graph: {e}")))
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| XeloxyError::io(parent, e))?;
        }
        let raw = serde_json::to_string_pretty(self)?;
        std::fs::write(path, raw).map_err(|e| XeloxyError::io(path, e))
    }
}
