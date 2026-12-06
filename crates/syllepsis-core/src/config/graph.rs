//! Graph view settings.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// When the graph trusts the embeddings enough to lay notes out by meaning.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GraphConfig {
    /// Share of embeddable notes (with text, allowed search artifacts) that must have a fresh
    /// vector for the semantic modes to lay out by embedding; below it they fall back to the
    /// category layout. Below 1.0 so one note awaiting re-embedding after an edit does not flip
    /// the whole graph; the unembedded notes are placed beside their category peers.
    pub minimum_embedded_fraction: f32,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Default for GraphConfig {
    fn default() -> Self {
        GraphConfig {
            minimum_embedded_fraction: 0.9,
            extra: BTreeMap::new(),
        }
    }
}
