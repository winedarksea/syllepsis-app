//! Operational configuration. Per AGENTS.md there are **no magic numbers** scattered
//! through the code: every threshold, timing, and default lives here as a typed field
//! so it can be persisted per-book and tuned without code changes.
//!
//! Defaults encode the values called out in the design docs (summary warning limits,
//! vanish/deletion delays, unlock delay, chunk size, RRF constant).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Root configuration grouped into domain-specific sub-configs (one reason to change each).
/// Every persisted sub-config also carries an `extra` map of keys this build does not know, so a
/// settings save never drops a newer build's knob (see [`Config::restore_nested_unknown_keys_from`]).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub markdown: MarkdownConfig,
    pub summary: SummaryConfig,
    pub cleanup: CleanupConfig,
    pub privacy: PrivacyConfig,
    pub embedding: EmbeddingConfig,
    pub search: SearchConfig,
    pub llm: LlmConfig,
    pub sync: SyncConfig,
    pub publish: PublishConfig,
    /// Top-level `_config.yaml` sections this build does not know (written by a newer build, a
    /// sync peer, or the user in another editor). Captured on parse and written back verbatim so
    /// a save never drops them; `BTreeMap` keeps their output order stable across rewrites.
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Config {
    /// Replace configuration values that were valid in older builds but no longer identify a
    /// canonical model. Returning whether anything changed lets book loading persist the
    /// migration once instead of repeatedly interpreting legacy values at every call site.
    pub fn migrate_legacy_values(&mut self) -> bool {
        self.embedding.migrate_legacy_model_id()
    }
}

/// The markdown dialect identifier written to every file's frontmatter so files read
/// outside the app can be traced back to their origin format.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MarkdownConfig {
    pub dialect_version: String,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Default for MarkdownConfig {
    fn default() -> Self {
        MarkdownConfig {
            dialect_version: "syllepsis_001".to_string(),
            extra: BTreeMap::new(),
        }
    }
}

/// Thresholds for the summary/full-description alignment warning.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SummaryConfig {
    /// Warn if the summary exceeds this many characters...
    pub max_chars: usize,
    /// ...or exceeds this fraction of the full description (whichever limit is larger).
    pub max_fraction_of_body: f32,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Default for SummaryConfig {
    fn default() -> Self {
        SummaryConfig {
            max_chars: 250,
            max_fraction_of_body: 0.10,
            extra: BTreeMap::new(),
        }
    }
}

/// Timings for archival, vanishing notes, and delayed deletion.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CleanupConfig {
    /// Default lifespan for a "vanishing" note set at creation.
    pub default_vanish_days: u32,
    /// Delay between "mark for deletion" and permanent removal.
    pub deletion_delay_days: u32,
    /// Days a done/cancelled todo line lingers before moving to the todo archive.
    pub todo_archive_days: u32,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Default for CleanupConfig {
    fn default() -> Self {
        CleanupConfig {
            default_vanish_days: 180,
            deletion_delay_days: 30,
            todo_archive_days: 14,
            extra: BTreeMap::new(),
        }
    }
}

/// Self-protection delays for locked/deleted content (protecting the user from themselves).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PrivacyConfig {
    /// Hours before a proposed rewrite to a locked note may be merged.
    pub unlock_delay_hours: u32,
    /// Hours before a delete/unlock confirmation takes effect.
    pub confirmation_delay_hours: u32,
    /// Minutes of inactivity before an unlocked PIN-lock session (privacy-security.md
    /// "PIN-Locked Notes") auto-relocks. The session itself lives in the tauri shell
    /// (`PinSession`, process memory only); this is just the configured timeout.
    pub pin_idle_relock_minutes: u32,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl PrivacyConfig {
    /// Shortest PIN (in characters) accepted when setting or changing a book PIN. A compile-time
    /// constant rather than a persisted field so a synced `config.json` cannot lower it. Matches
    /// the settings UI check; the KDF cost, not this floor, is what slows offline guessing against
    /// the synced `_pinlock.json` (privacy-security.md "PIN-Locked Notes").
    pub const MINIMUM_PIN_LENGTH_CHARACTERS: usize = 4;
}

impl Default for PrivacyConfig {
    fn default() -> Self {
        PrivacyConfig {
            unlock_delay_hours: 24,
            confirmation_delay_hours: 24,
            pin_idle_relock_minutes: 15,
            extra: BTreeMap::new(),
        }
    }
}

/// Embedding/chunking parameters for the local vector pipeline.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EmbeddingConfig {
    /// Notes longer than this many tokens are chunked, one vector per chunk.
    pub chunk_token_limit: usize,
    /// Token overlap between adjacent chunks to preserve context at boundaries.
    pub chunk_overlap_tokens: usize,
    /// Vector dimensionality. The default [`crate::embeddings`] provider is a deterministic
    /// feature-hashing embedder at this width; an ONNX model swapped in behind the
    /// `EmbeddingProvider` seam fixes its own native dimension; canonical vectors use 256 MRL
    /// dimensions.
    pub dimensions: usize,
    /// Which embedding model to use. The default is the built-in EmbeddingGemma ONNX export.
    pub model_id: String,
    /// Optional Matryoshka truncation for the ONNX embedder: keep only the first N dimensions of
    /// each vector (re-normalized) for cheaper storage. `None` keeps the model's native width.
    /// Ignored by the hashing embedder.
    pub matryoshka_dims: Option<usize>,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Default for EmbeddingConfig {
    fn default() -> Self {
        EmbeddingConfig {
            chunk_token_limit: 512,
            chunk_overlap_tokens: 64,
            dimensions: 256,
            model_id: crate::onnx::manifest::EMBEDDINGGEMMA_ID.to_string(),
            matryoshka_dims: Some(256),
            extra: BTreeMap::new(),
        }
    }
}

impl EmbeddingConfig {
    pub fn migrate_legacy_model_id(&mut self) -> bool {
        if self.model_id == crate::onnx::manifest::LEGACY_QWEN3_EMBEDDING_ID {
            self.model_id = crate::onnx::manifest::EMBEDDINGGEMMA_ID.to_string();
            self.dimensions = 256;
            self.matryoshka_dims = Some(256);
            return true;
        }
        false
    }
}

#[cfg(test)]
mod embedding_config_tests {
    use super::*;

    #[test]
    fn default_embedding_model_is_embeddinggemma_at_256_dimensions() {
        let config = EmbeddingConfig::default();
        assert_eq!(config.model_id, crate::onnx::manifest::EMBEDDINGGEMMA_ID);
        assert_eq!(config.dimensions, 256);
        assert_eq!(config.matryoshka_dims, Some(256));
    }

    #[test]
    fn legacy_qwen_model_id_migrates_to_embeddinggemma() {
        let mut config = EmbeddingConfig {
            model_id: crate::onnx::manifest::LEGACY_QWEN3_EMBEDDING_ID.to_string(),
            dimensions: 1_024,
            matryoshka_dims: Some(1_024),
            ..EmbeddingConfig::default()
        };

        assert!(config.migrate_legacy_model_id());
        assert_eq!(config.model_id, crate::onnx::manifest::EMBEDDINGGEMMA_ID);
        assert_eq!(config.dimensions, 256);
        assert_eq!(config.matryoshka_dims, Some(256));
        assert!(!config.migrate_legacy_model_id());
    }
}

/// Search fusion and ranking parameters.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchConfig {
    /// Reciprocal Rank Fusion constant `k` (smoothing factor over result ranks).
    pub rrf_k: f32,
    /// How much category membership upweights vector similarity in the related carousel.
    pub category_upweight: f32,
    /// BM25 term-frequency saturation parameter `k1`.
    pub bm25_k1: f32,
    /// BM25 length-normalization parameter `b` (0 = none, 1 = full).
    pub bm25_b: f32,
    /// Maximum hits returned by a full search query.
    pub result_limit: usize,
    /// Number of neighbors shown in the related carousel.
    pub related_limit: usize,
    /// Cosine-similarity floor above which two notes are flagged as near-duplicates by the
    /// embedding diagnostics.
    pub duplicate_similarity: f32,
    /// Cosine-similarity ceiling below which a note's nearest neighbor is so weak the note is
    /// flagged as a blind spot (poorly connected to the rest of the book).
    pub blind_spot_similarity: f32,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Default for SearchConfig {
    fn default() -> Self {
        SearchConfig {
            rrf_k: 60.0,
            category_upweight: 1.25,
            bm25_k1: 1.2,
            bm25_b: 0.75,
            result_limit: 200,
            related_limit: 8,
            duplicate_similarity: 0.92,
            blind_spot_similarity: 0.15,
            extra: BTreeMap::new(),
        }
    }
}

/// LLM features. The default is local inference through the bundled ONNX model. If the model is
/// not cached or loadable, generation returns a clear setup error.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LlmConfig {
    /// Master switch for cloud/local LLM calls.
    pub enabled: bool,
    /// Identifier of the configured provider: `local` (the bundled ONNX model, feature `onnx`) or
    /// a cloud/server provider (e.g. `anthropic`, `openai_compatible`).
    pub provider: String,
    /// Manifest id of the bundled local model used when `provider = "local"`.
    pub local_model: String,
    /// Maximum tokens the local model generates per call (bounds latency on CPU).
    pub max_new_tokens: usize,
    /// Accept generated proposals automatically instead of queuing them for review.
    pub auto_accept: bool,
    /// Per-task model routing.
    pub routing: LlmRouting,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Default for LlmConfig {
    fn default() -> Self {
        LlmConfig {
            enabled: true,
            provider: crate::llm::selection::LOCAL_PROVIDER.to_string(),
            local_model: crate::onnx::manifest::BUNDLED_LLM_ID.to_string(),
            max_new_tokens: 2048,
            auto_accept: false,
            routing: LlmRouting::default(),
            extra: BTreeMap::new(),
        }
    }
}

/// Sync & backup settings (Phase 4, sync-backup.md). Markdown stays the source of truth; a
/// per-note CRDT sidecar captures the convergent edit history so concurrent edits on different
/// devices merge instead of clobbering. Sync targets a user-owned cloud store behind the
/// [`SyncProvider`](crate::sync::SyncProvider) seam — the app hosts nothing itself.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncConfig {
    /// Master switch. When false the sync engine never runs (pure local-file editing); CRDT
    /// sidecars are not maintained.
    pub enabled: bool,
    /// Which CRDT backend manages per-note sidecars: `lww` (built-in last-writer-wins register,
    /// always available, deterministic) or `loro` (fine-grained text CRDT — true character-level
    /// merge — which requires the `loro` Cargo feature; absent it, selection falls back to `lww`).
    pub crdt_backend: String,
    /// Filename marker for conflict copies the engine writes when both sides changed the same file
    /// and one variant cannot stay live (`{stem}.{marker}-{hash8}.{ext}`, the hash naming the losing
    /// bytes; see `sync/engine/conflict_copy.rs`). A plain note's copy also gets a fresh note id;
    /// a PIN-locked or unparseable note's copy keeps its bytes under an extra `.txt` suffix so the
    /// note scan never indexes it. Conflict copies are themselves synced so every device sees the same set, then the user
    /// resolves and deletes them.
    pub conflict_marker: String,
    /// Clock-skew guard: a markdown file whose on-disk mtime leads its sidecar by less than this
    /// many seconds is treated as the same logical edit and not re-ingested as an external change.
    pub external_edit_skew_secs: i64,
    /// Optional human-facing author for shared books: stamped onto this device's cloud-index
    /// fragment so a file's latest change can be attributed to a person, not just a device. Empty
    /// falls back to the device actor id, so single-user use needs no setup.
    pub author: String,
    /// When one pass may delete local files to match the remote (see [`SyncLocalDeletionGuardConfig`]).
    pub local_deletion_guard: SyncLocalDeletionGuardConfig,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Default for SyncConfig {
    fn default() -> Self {
        SyncConfig {
            enabled: true,
            crdt_backend: crate::crdt::LORO_BACKEND.to_string(),
            conflict_marker: "conflict".to_string(),
            external_edit_skew_secs: 2,
            author: String::new(),
            local_deletion_guard: SyncLocalDeletionGuardConfig::default(),
            extra: BTreeMap::new(),
        }
    }
}

/// Limits on how many local files one sync pass may move to the sync trash because the remote no
/// longer lists them. A remote that holds *none* of the synced files is far more often the wrong
/// folder (re-pointed sync, another notebook's folder, a half-mounted drive) than a real mass
/// delete, so a pass whose deletions exceed both limits is refused before anything is touched.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncLocalDeletionGuardConfig {
    /// A pass may always delete up to this many local files, so small books and ordinary deletes
    /// on another device never trip the guard.
    pub local_deletions_always_allowed_per_pass: usize,
    /// Above that count, a pass is refused when it would delete more than this fraction of the
    /// local syncable files.
    pub max_local_deletion_fraction_per_pass: f64,
}

impl Default for SyncLocalDeletionGuardConfig {
    fn default() -> Self {
        SyncLocalDeletionGuardConfig {
            local_deletions_always_allowed_per_pass: 2,
            max_local_deletion_fraction_per_pass: 0.5,
        }
    }
}

/// Which page layout a static-site publish produces (platform-infra.md "Publishing").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PageMode {
    /// Everything on one `index.html`, as today.
    Single,
    /// One page per top-level chapter (category), plus an index/TOC page.
    #[default]
    PerChapter,
    /// One page per note, plus an index/TOC page.
    PerNote,
}

/// Static-site publish settings (platform-infra.md "Import / Export / Serving"). Controls page
/// layout and the SEO metadata emitted per page; `base_url` gates the artifacts (sitemap, feed,
/// canonical/og:url) that only make sense once the site has a real published address.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PublishConfig {
    /// Site title shown in the header and `<title>`; falls back to [`crate::storage::BookMetadata::name`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub site_title: Option<String>,
    /// Author name, surfaced in the feed and page metadata.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// Meta description for the index page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Published site's base URL (no trailing slash). When set, canonical/og:url links,
    /// `sitemap.xml`, and `feed.xml` are emitted; when unset those are skipped since a relative
    /// static export has no fixed address to point them at.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    pub page_mode: PageMode,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl PublishConfig {
    /// Strip any trailing slashes from `base_url` (an empty result is treated as unset). Called
    /// when the config is saved so every reader downstream can assume the invariant.
    pub fn normalize(&mut self) {
        if let Some(url) = &mut self.base_url {
            while url.ends_with('/') {
                url.pop();
            }
            if url.is_empty() {
                self.base_url = None;
            }
        }
    }
}

#[cfg(test)]
mod publish_config_tests {
    use super::*;

    #[test]
    fn normalize_strips_trailing_slashes_and_clears_empty() {
        let mut cfg = PublishConfig {
            base_url: Some("https://example.com/book///".to_string()),
            ..Default::default()
        };
        cfg.normalize();
        assert_eq!(cfg.base_url.as_deref(), Some("https://example.com/book"));

        let mut cfg = PublishConfig {
            base_url: Some("///".to_string()),
            ..Default::default()
        };
        cfg.normalize();
        assert_eq!(cfg.base_url, None);
    }

    #[test]
    fn default_page_mode_is_per_chapter() {
        assert_eq!(PublishConfig::default().page_mode, PageMode::PerChapter);
    }
}

/// Resource limits for the WASM plugin sandbox (`plugin::host`). App-level, not a [`Config`]
/// field: the host is loaded once at startup, before any book is open, so a per-book value would
/// never be read. Each limit caps one way a buggy or hostile plugin could hang or exhaust the app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PluginSandboxConfig {
    /// Wall-clock cap for one `render` call. Renders run synchronously during editing and every
    /// export/publish code block, so they must be short.
    pub render_call_timeout_ms: u64,
    /// Wall-clock cap for one `import` call. Parsing a large PDF legitimately takes seconds.
    pub import_call_timeout_ms: u64,
    /// Maximum linear memory per plugin, in 64 KiB WASM pages (4096 pages = 256 MiB); sized so an
    /// import plugin can hold a large input file plus its parse tree.
    pub max_memory_pages: u32,
}

impl Default for PluginSandboxConfig {
    fn default() -> Self {
        PluginSandboxConfig {
            render_call_timeout_ms: 2_000,
            import_call_timeout_ms: 60_000,
            max_memory_pages: 4_096,
        }
    }
}

/// A concrete model on a concrete provider. Routing uses this instead of a bare model string so
/// "summarize locally, fact-check in cloud" is representable without guessing from model names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelRef {
    pub provider: String,
    pub model: String,
}

impl ModelRef {
    pub fn new(provider: impl Into<String>, model: impl Into<String>) -> ModelRef {
        ModelRef {
            provider: provider.into(),
            model: model.into(),
        }
    }

    pub fn local_builtin() -> ModelRef {
        ModelRef::new(
            crate::llm::selection::LOCAL_PROVIDER,
            crate::onnx::manifest::BUNDLED_LLM_ID,
        )
    }
}

impl Default for ModelRef {
    fn default() -> Self {
        ModelRef::local_builtin()
    }
}

/// Which model handles each task (model-router pattern). Reasoning-heavy tasks (fact check,
/// devil's advocate, rewrites) route to the most capable model; mechanical tasks (summaries,
/// grammar, category suggestions) route to the fast, inexpensive one.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LlmRouting {
    pub summarize: ModelRef,
    pub fact_check: ModelRef,
    pub devils_advocate: ModelRef,
    pub grammar: ModelRef,
    pub category_suggest: ModelRef,
    pub rewrite: ModelRef,
    pub import_split: ModelRef,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Default for LlmRouting {
    fn default() -> Self {
        let local = ModelRef::local_builtin();
        LlmRouting {
            summarize: local.clone(),
            fact_check: local.clone(),
            devils_advocate: local.clone(),
            grammar: local.clone(),
            category_suggest: local.clone(),
            rewrite: local.clone(),
            import_split: local,
            extra: BTreeMap::new(),
        }
    }
}

#[cfg(test)]
mod llm_routing_tests {
    use super::*;

    #[test]
    fn old_configs_without_import_split_deserialize_to_the_local_default() {
        let json = r#"{"summarize": {"provider": "anthropic", "model": "claude-sonnet"}}"#;
        let routing: LlmRouting = serde_json::from_str(json).unwrap();
        assert_eq!(routing.summarize.provider, "anthropic");
        assert_eq!(routing.import_split, ModelRef::local_builtin());
    }
}

// Accepted ranges and `validate()` for each sub-config live in a sibling file to keep this one
// focused on the persisted shape.
mod unknown_keys;
mod validation;
pub use validation::ConfigValidationError;
