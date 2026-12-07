//! Per-book pack import manifests: the authoritative record of which notes belong to a pack and
//! what baseline content was imported (hash + CRDT snapshot) so re-import can detect local edits
//! without relying on an eager flag.
//!
//! Each pack gets its own file at `_packs/{pack_id}.json`. `_packs/` syncs (cloud and git) like
//! any other book file, so a second device sees the baselines and can update an unmodified note
//! instead of asking. Because it travels, it must not leak locked or withheld notes: PIN lock
//! scrubs a note's snapshot and hash from every manifest and conflict copy (again after each
//! sync pass that brings one in), and git withholds manifests that name withheld notes (see [`pack_manifest_privacy`](super::pack_manifest_privacy)).
//!
//! A sync conflict leaves `_packs/{pack_id}.{marker}-{hash}.json` copies. They are never loaded:
//! a file is used only if its `pack_id` field names the requested pack, so the notes only a
//! copy covers have no baseline and fall back to an explicit choice (default Skip).

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::app::pack_manifest_privacy::back_up_unreadable_pack_manifest;
use crate::error::CoreResult;
use crate::storage::atomic::write_atomic;
use crate::storage::layout;

/// Per-note baseline recorded at import time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteBaseline {
    /// The pack version at which this baseline was captured.
    pub pack_version: String,
    /// SHA-256 hex over the imported title, summary, categories (as stored, after mapping) and
    /// body — used for modification detection, so a local edit to any field the import would
    /// replace marks the note locally modified (see `app::pack::classify`). Empty = absent: a PIN
    /// lock clears it (an unsalted hash of known text confirms a guess), and a baseline without
    /// one never counts as unchanged, so the note needs an explicit choice (default Skip).
    #[serde(default)]
    pub base_tracked_content_sha256: String,
    /// Which CRDT backend was active when the baseline was captured (`lww` or `loro`).
    pub crdt_backend: String,
    /// Base-64 CRDT snapshot holding the imported body, an ancestor of the note's live sidecar.
    /// Present when Loro was active; used for 3-way merge. May be absent for LWW-captured baselines (empty string = absent).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub base_crdt_snapshot_b64: String,
    /// Fields a newer version wrote, kept so a rewrite here (a PIN-lock scrub) does not drop them.
    #[serde(flatten)]
    pub unknown_fields: BTreeMap<String, serde_json::Value>,
}

/// The manifest for one pack inside a book: membership list + per-note baselines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct BookPackManifest {
    pub pack_id: String,
    pub version: String,
    pub imported_at: String,
    /// `note_id (string) → NoteBaseline`
    pub notes: BTreeMap<String, NoteBaseline>,
    /// Fields a newer version wrote, kept so a rewrite here does not drop them.
    #[serde(flatten)]
    pub unknown_fields: BTreeMap<String, serde_json::Value>,
}

impl BookPackManifest {
    pub fn new(pack_id: impl Into<String>, version: impl Into<String>) -> Self {
        BookPackManifest {
            pack_id: pack_id.into(),
            version: version.into(),
            imported_at: chrono::Utc::now().to_rfc3339(),
            notes: BTreeMap::new(),
            unknown_fields: BTreeMap::new(),
        }
    }

    /// Load the manifest for `pack_id` from `book_root/_packs/{pack_id}.json`. Returns a fresh
    /// default manifest when the file does not exist yet, fails to parse, or describes another
    /// pack (a conflict copy whose stem was chosen as a pack id): a corrupt manifest must not
    /// hard-fail an import, and the no-baseline path is the safe one (every existing note needs
    /// an explicit choice). [`save`](Self::save) backs such a file up before replacing it.
    pub fn load(book_root: &Path, pack_id: &str) -> CoreResult<Self> {
        // A pack id is attacker-controlled (it is read straight out of the pack file), so an
        // unsafe id is a hard error on both load and save rather than a degraded-but-continue
        // case: importing under a traversing id must not proceed at all.
        let path = layout::pack_manifest_path(book_root, pack_id)?;
        let fresh = || BookPackManifest {
            pack_id: pack_id.to_string(),
            ..Default::default()
        };
        Ok(std::fs::read(&path)
            .ok()
            .and_then(|bytes| parse_manifest_for_pack(&bytes, pack_id))
            .unwrap_or_else(fresh))
    }

    /// Persist the manifest to `book_root/_packs/{pack_id}.json`, creating the `_packs/`
    /// directory if it doesn't exist yet. A file there that is not a readable manifest for this
    /// pack is first copied to the device-local backup directory (see
    /// [`back_up_unreadable_pack_manifest`]), so overwriting it never destroys the only copy.
    pub fn save(&self, book_root: &Path) -> CoreResult<()> {
        let path = layout::pack_manifest_path(book_root, &self.pack_id)?;
        match std::fs::read(&path) {
            Ok(existing) if parse_manifest_for_pack(&existing, &self.pack_id).is_none() => {
                back_up_unreadable_pack_manifest(book_root, &self.pack_id, &existing)?;
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        write_atomic(&path, serde_json::to_string_pretty(self)?.as_bytes())?;
        Ok(())
    }
}

/// `bytes` as the manifest of `pack_id`, or `None` if they do not parse or name another pack.
fn parse_manifest_for_pack(bytes: &[u8], pack_id: &str) -> Option<BookPackManifest> {
    serde_json::from_slice::<BookPackManifest>(bytes)
        .ok()
        .filter(|manifest| manifest.pack_id == pack_id)
}
