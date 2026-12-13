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
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct Config {
    pub markdown: MarkdownConfig,
    pub summary: SummaryConfig,
    pub cleanup: CleanupConfig,
    pub privacy: PrivacyConfig,
    pub embedding: EmbeddingConfig,
    pub search: SearchConfig,
    pub graph: GraphConfig,
    pub llm: LlmConfig,
    pub sync: SyncConfig,
    pub publish: PublishConfig,
    pub book_render: BookRenderConfig,
    /// Passage-level overlap detection thresholds.
    pub overlap: OverlapConfig,
    /// Merge follow-through (redirects from merged sources to their target).
    pub merge: MergeConfig,
    /// Similarity-ranked placement suggestions (nearest sorted notes, suggested category).
    pub placement: PlacementConfig,
    /// Text import's "possibly already in the book" check.
    pub import_duplicates: ImportDuplicateCheckConfig,
    /// Notebox Orphan/Dusty/Evergreen badge thresholds.
    pub notebox_badges: NoteboxBadgesConfig,
    /// Top-level `_config.yaml` sections this build does not know (written by a newer build, a
    /// sync peer, or the user in another editor). Captured on parse and written back verbatim so
    /// a save never drops them; `BTreeMap` keeps their output order stable across rewrites.
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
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
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct MarkdownConfig {
    pub dialect_version: String,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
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
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct SummaryConfig {
    /// Warn if the summary exceeds this many characters...
    pub max_chars: usize,
    /// ...or exceeds this fraction of the full description (whichever limit is larger).
    pub max_fraction_of_body: f32,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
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
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct CleanupConfig {
    /// Default lifespan for a "vanishing" note set at creation.
    pub default_vanish_days: u32,
    /// Delay between "mark for deletion" and permanent removal.
    pub deletion_delay_days: u32,
    /// Days a done/cancelled todo line lingers before moving to the todo archive.
    pub todo_archive_days: u32,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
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
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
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
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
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
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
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
    /// Per-paragraph passage segmentation (sidecar v2).
    pub passages: PassageConfig,
    /// Token budget of a note's full-note vector; longer notes keep an equal head and tail. The
    /// embedder uses `min(this, model context)`, and the settings updater caps it at the model's
    /// context. Changing it re-embeds only full-note vectors (it is part of their source hash).
    pub max_document_tokens: usize,
    /// Picture / Drawing image embedding (multimodal models).
    pub images: ImageEmbeddingConfig,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

/// Default [`EmbeddingConfig::max_document_tokens`]. The WU0 spike measured EmbeddingGemma 2
/// (int8, CPU) at 4.8 s for a 2,048-token pass and 15 s / 4 GB RSS at 4,096, against a 1.5 s
/// budget for the 8k / 4k defaults; 2,048 is the floor that rule falls back to.
pub const DEFAULT_MAX_DOCUMENT_TOKENS: usize = 2_048;

impl Default for EmbeddingConfig {
    fn default() -> Self {
        EmbeddingConfig {
            chunk_token_limit: 512,
            chunk_overlap_tokens: 64,
            dimensions: 256,
            model_id: crate::onnx::manifest::EMBEDDINGGEMMA_ID.to_string(),
            matryoshka_dims: Some(256),
            passages: PassageConfig::default(),
            max_document_tokens: DEFAULT_MAX_DOCUMENT_TOKENS,
            images: ImageEmbeddingConfig::default(),
            extra: BTreeMap::new(),
        }
    }
}

impl EmbeddingConfig {
    /// Move a retired embedder id (see `LEGACY_EMBEDDING_MODEL_IDS`) to the current default.
    /// Dimensions reset to the canonical 256 because the retired models' widths differ.
    pub fn migrate_legacy_model_id(&mut self) -> bool {
        if crate::onnx::manifest::LEGACY_EMBEDDING_MODEL_IDS.contains(&self.model_id.as_str()) {
            self.model_id = crate::onnx::manifest::EMBEDDINGGEMMA_ID.to_string();
            self.dimensions = 256;
            self.matryoshka_dims = Some(256);
            return true;
        }
        false
    }
}

/// Search fusion and ranking parameters.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct SearchConfig {
    /// Reciprocal Rank Fusion constant `k` (smoothing factor over result ranks).
    pub rrf_k: f32,
    /// Multiplier on the vector lane's RRF contributions, relative to the exact and keyword
    /// lanes' fixed 1.0. Above 1 so a semantically close note can outrank one whose only link
    /// to the query is a shared common word.
    pub rrf_vector_weight: f32,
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
    /// Raw cosine floor for the related carousel: weaker neighbors are not shown, so the carousel
    /// does not fill its slots with unrelated notes. Compared before the category upweight.
    pub related_minimum_similarity: f32,
    /// Matching passages (heading, excerpt, quote) attached to each returned hit; 0 turns them off.
    pub max_passages_per_hit: usize,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Default for SearchConfig {
    fn default() -> Self {
        SearchConfig {
            rrf_k: 60.0,
            rrf_vector_weight: 2.0,
            category_upweight: 1.25,
            bm25_k1: 1.2,
            bm25_b: 0.75,
            result_limit: 200,
            related_limit: 8,
            duplicate_similarity: 0.92,
            blind_spot_similarity: 0.15,
            related_minimum_similarity: 0.3,
            max_passages_per_hit: 2,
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
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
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
    /// When one pass may delete files on either side to match the other (see
    /// [`SyncMassDeletionGuardConfig`]).
    pub mass_deletion_guard: SyncMassDeletionGuardConfig,
    /// Batching for the desktop app's watcher of changes made by other programs.
    pub external_change_watcher: ExternalChangeWatcherConfig,
    /// A path deferred by this many passes in a row is listed in the report's
    /// `persistently_deferred`: a deferral is normally settled by the next pass, so a streak means
    /// something (an unreadable remote file, a remote that keeps changing) needs attention.
    pub persistently_deferred_after_consecutive_passes: u32,
    /// Plain-folder remotes memoize file hashes by stat; a file whose mtime was less than this
    /// many milliseconds old when hashed is never memoized (the racy-git rule): a same-size
    /// rewrite inside the filesystem's mtime granularity would not move the mtime. Must cover the
    /// coarsest granularity a sync folder plausibly has (FAT/exFAT 2 s; HFS+, network mounts 1 s).
    pub folder_listing_racy_mtime_window_milliseconds: u64,
    /// Whether everyday cloud sync (Google Drive and other human-readable remotes) also carries
    /// the per-note embedding records (`_embeddings/{ulid}.svec`), so a device that cannot or
    /// does not generate vectors (a phone) still gets semantic search from one that does. Records
    /// are never merged: concurrent copies keep the better-ranked one, and a stale copy is
    /// regenerated locally. CRDT sidecars stay local on those remotes either way. Turning this off
    /// stops the exchange; records already on the remote are left there.
    pub share_embeddings_via_cloud: bool,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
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
            mass_deletion_guard: SyncMassDeletionGuardConfig::default(),
            external_change_watcher: ExternalChangeWatcherConfig::default(),
            persistently_deferred_after_consecutive_passes: 3,
            folder_listing_racy_mtime_window_milliseconds: 2_000,
            share_embeddings_via_cloud: true,
            extra: BTreeMap::new(),
        }
    }
}

/// Limits on how many files one sync pass may delete on either side because the other side no
/// longer has them. A side that holds *none* of the synced files is far more often the wrong
/// folder (re-pointed sync, another notebook's folder, a half-mounted drive, a vanished local notes
/// folder) than a real mass delete. A pass is refused before anything is touched (see
/// `sync/deletion_guard.rs`) when, in either direction, it would delete anything to match an
/// empty other side, or more than `floor(max_deletion_fraction_per_pass × side)` files, unless
/// that is at most `deletions_always_allowed_per_pass` files *and* at least that many files
/// survive on the side. The same limits apply to local deletions (counted against the local
/// syncable files) and remote deletions (counted against the remote's).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct SyncMassDeletionGuardConfig {
    /// A pass may delete up to this many files on one side beyond the fraction, as long as at
    /// least this many files remain there: ordinary deletes pass, but a tiny book is never
    /// emptied unasked (3 files, 2 deleted, is refused with the default 2).
    pub deletions_always_allowed_per_pass: usize,
    /// A pass may delete up to `floor(fraction × files on the side it deletes from)`; more is
    /// refused unless the always-allowed rule above admits it.
    pub max_deletion_fraction_per_pass: f64,
}

impl Default for SyncMassDeletionGuardConfig {
    fn default() -> Self {
        SyncMassDeletionGuardConfig {
            deletions_always_allowed_per_pass: 2,
            max_deletion_fraction_per_pass: 0.5,
        }
    }
}

/// A save from another program, or a sync pull, arrives as a burst of file events; the watcher
/// acts once per burst so rescans and view refreshes stay rare.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ExternalChangeWatcherConfig {
    /// A batch closes after this long without a new event.
    pub quiet_period_milliseconds: u64,
    /// ...or after this long in total, so a continuous stream of writes is still handled.
    pub maximum_batch_delay_milliseconds: u64,
}

impl Default for ExternalChangeWatcherConfig {
    fn default() -> Self {
        ExternalChangeWatcherConfig {
            quiet_period_milliseconds: 300,
            maximum_batch_delay_milliseconds: 2_000,
        }
    }
}

/// Which page layout a static-site publish produces (platform-infra.md "Publishing").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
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
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct PublishConfig {
    /// Site title shown in the header and `<title>`; falls back to [`crate::storage::BookMetadata::name`].
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub site_title: Option<String>,
    /// Author name, surfaced in the feed and page metadata.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub author: Option<String>,
    /// Meta description for the index page.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub description: Option<String>,
    /// Published site's base URL (no trailing slash). When set, canonical/og:url links,
    /// `sitemap.xml`, and `feed.xml` are emitted; when unset those are skipped since a relative
    /// static export has no fixed address to point them at.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub base_url: Option<String>,
    pub page_mode: PageMode,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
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

/// Book-view rendering limits, shared by the in-app book view, Markdown/HTML export, and publish.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct BookRenderConfig {
    /// Deepest list nesting rendered. Consecutive bullet notes nest one level each, so an
    /// imported N-item bullet list is an N-deep chain; uncapped, indentation grows as N² bytes.
    /// Items past the cap render as siblings at this depth.
    pub max_list_nesting_depth: u16,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Default for BookRenderConfig {
    fn default() -> Self {
        BookRenderConfig {
            max_list_nesting_depth: 16,
            extra: BTreeMap::new(),
        }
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

// Accepted ranges and `validate()` for each sub-config live in a sibling file to keep this one
// focused on the persisted shape.
#[cfg(test)]
mod tests;
mod unknown_keys;
pub use unknown_keys::SkippedPromptOverrides;
mod validation;
pub use validation::ConfigValidationError;
mod llm;
pub use llm::{LlmCategoryReplyLimits, LlmConfig, LlmRouting, ModelRef};
mod graph;
pub use graph::{
    GraphAutomaticLayoutConfig, GraphConfig, GraphLayoutGeometryConfig, GraphSemanticLayoutConfig,
    GraphTimelineLayoutConfig, GraphUnembeddedPlacementConfig,
};
mod images;
mod passages;
pub use images::{ImageEmbeddingConfig, DEFAULT_IMAGE_SOFT_TOKEN_BUDGET};
pub use passages::{PassageConfig, MAX_PASSAGE_WORDS_WITHIN_CONTEXT, MAX_STORED_PASSAGES_PER_NOTE};
mod overlap;
pub use overlap::OverlapConfig;
mod merge;
pub use merge::MergeConfig;
mod placement;
pub use placement::PlacementConfig;
mod import_duplicates;
pub use import_duplicates::ImportDuplicateCheckConfig;
mod notebox_badges;
pub use notebox_badges::NoteboxBadgesConfig;
