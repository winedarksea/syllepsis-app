//! Application command surface for knowledge packs (core-concepts.md): exporting a curated set of
//! notes as a distributable [`Pack`], previewing what an incoming pack would do to the current
//! book (category mapping + per-note status), and importing it with baseline-grounded modification
//! detection and a per-note resolution wizard for locally-modified notes.
//!
//! Framework-agnostic operations over a [`Book`](crate::storage::Book), like the rest of
//! [`crate::app`]. Split by stage: `export` (selection + privacy filtering), `classify` (per-note
//! status and which resolutions can really be honored), `preview`, `import`, and `baseline`
//! (baseline capture + Loro 3-way merge).

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::CoreResult;
use crate::pack::{Pack, PackManifest};

mod baseline;
mod classify;
mod export;
mod import;
mod import_categories;
mod preview;

pub use export::{
    build_pack, build_pack_with_key, export_pack, export_pack_with_key, preview_export,
};
pub use import::{import_pack, import_pack_as_new_book};
pub use preview::preview_import;

/// How a PIN-locked note is handled when it falls within an export selection (privacy-security.md
/// "PIN-Locked Notes": packs never contain ciphertext).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum LockedNoteHandling {
    /// Leave the note out of the pack entirely (default — no session key required).
    #[default]
    Skip,
    /// Decrypt the note (and its sealed commentary, when bundled) and bundle it as plaintext.
    /// Requires a verified session key; the *original* note on disk is untouched, only the pack's
    /// copy is plaintext.
    Decrypt,
}

/// What to put in an exported pack: the manifest fields plus the note selection. A note is
/// included if it carries one of `categories` **or** is named directly in `note_ids` (so an author
/// can export "everything tagged #permaculture, plus these three extras"). When `export_all` is
/// true the category/id filters are ignored and every non-deleted note is included. Hidden notes
/// (and notes in hidden categories) never leave the device, whatever the selection says.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ExportSpec {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub note_ids: Vec<String>,
    #[serde(default)]
    pub export_all: bool,
    /// When true, commentary children of exported notes are bundled into `pack.commentary`.
    /// Default false — commentary is private and off by default.
    #[serde(default)]
    pub include_commentary: bool,
    /// How to handle PIN-locked notes that fall within the selection.
    #[serde(default)]
    pub locked_note_handling: LockedNoteHandling,
}

/// What a pack built from an [`ExportSpec`] would hold, and what would stay home, so the author
/// can check both before a file is written. Counted by the exporter's own selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ExportPreview {
    pub notes: usize,
    pub categories: usize,
    /// PIN-locked notes the selection covers, whether skipped or included as readable copies.
    pub locked_notes: usize,
    /// Notes the selection covers that are hidden, or in a category that hides its notes.
    pub hidden_notes: usize,
    pub commentary: usize,
}

/// Read a pack file from disk (the import UI's first step).
pub fn read_pack(path: &Path) -> CoreResult<Pack> {
    Pack::read_from(path)
}

/// What importing one note would do, so the user can deselect before committing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum ImportStatus {
    /// Not present in the book — a fresh add.
    New,
    /// Present from a previous import of this pack and unchanged since — will be overwritten.
    Update,
    /// Present but not provably unchanged (edited, PIN-locked, lifecycle-locked, or no baseline
    /// from this pack) — requires an explicit resolution from the user.
    LocallyModified,
}

/// One incoming note's preview row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ImportNotePreview {
    pub id: String,
    pub title: String,
    pub status: ImportStatus,
    /// The local note is PIN-locked (sealed, cannot be compared) or lifecycle-locked (rewrites
    /// become proposals), so it is never auto-updated. The status stays `LocallyModified`; this
    /// only lets the preview say "locked" instead of "locally edited".
    pub locked: bool,
    /// The resolutions [`import_pack`] will honor for this note (empty unless `LocallyModified`).
    /// Merge appears only when a real 3-way merge is possible; a PIN-locked note offers only Skip
    /// and Duplicate; a lifecycle-locked note offers Skip, Commentary and Duplicate (a requested
    /// Overwrite/Merge becomes a Commentary proposal, as the lock prescribes for any rewrite).
    /// Any other choice is skipped and reported, never silently substituted.
    pub available_resolutions: Vec<NoteResolution>,
}

/// A suggested mapping of an incoming category onto a local one (auto-suggesting near matches);
/// `suggested_local` is `None` when nothing matches and the import would create the category.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct CategoryMapping {
    pub incoming: String,
    pub suggested_local: Option<String>,
}

/// The full preview the import view renders before the user commits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ImportPreview {
    pub manifest: PackManifest,
    pub notes: Vec<ImportNotePreview>,
    pub category_suggestions: Vec<CategoryMapping>,
}

/// How to handle a locally-modified note when re-importing a pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum NoteResolution {
    /// Replace the local note's content with the pack's version and reset the baseline.
    Overwrite,
    /// 3-way CRDT merge (Loro) of the body: load the ancestor snapshot, apply the pack body as
    /// the remote edit, merge into the local live sidecar. Local title/summary are kept and
    /// categories are unioned. Only honored when Loro is active and a Loro baseline exists.
    Merge,
    /// Leave the local note untouched; create a `Proposal` commentary child with the pack body.
    Commentary,
    /// Create a new note from the pack content; the original note becomes the user's fork.
    Duplicate,
    /// Do nothing — skip this note.
    Skip,
}

/// Choices made in the import UI: which notes to actually import, how to rename incoming
/// categories onto local ones, and per-note resolutions for locally-modified notes.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ImportOptions {
    pub selected_note_ids: Vec<String>,
    #[serde(default)]
    pub category_map: BTreeMap<String, String>,
    /// Resolution for each locally-modified note. Absent = Skip (default).
    #[serde(default)]
    pub resolutions: BTreeMap<String, NoteResolution>,
}

/// What an import actually did — per-action counts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ImportReport {
    pub imported: Vec<String>,
    pub skipped_locally_modified: Vec<String>,
    /// Locally-modified notes left untouched because they are PIN-locked and the chosen
    /// resolution (Overwrite, Merge, Commentary) would write plaintext into or beside them.
    pub skipped_pin_locked: Vec<String>,
    /// Locally-modified notes left untouched because Merge was chosen but no real 3-way merge
    /// is possible (Loro inactive or no Loro baseline).
    pub skipped_merge_unavailable: Vec<String>,
    pub created_categories: Vec<String>,
    pub overwritten: Vec<String>,
    pub merged: Vec<String>,
    pub commentary_created: Vec<String>,
    pub duplicated: Vec<String>,
}

#[cfg(test)]
mod tests;
