//! Every asset reference the orphan sweep must honour. A missed reference deletes an image the
//! user still uses, so collection reports a skip reason whenever any source cannot be read in full.

use std::collections::HashSet;

use super::inline_asset_references_of;
use crate::error::CoreResult;
use crate::markdown::{parse_note, split_frontmatter};
use crate::model::{Note, World};
use crate::storage::{layout, Book, NoteStore};
use crate::sync::list_sync_trash_entries;

/// Assets referenced by uuid (`note.asset`, world backdrops) and by inline `assets/...` path.
#[derive(Debug, Default)]
pub(super) struct AssetReferences {
    pub(super) uuids: HashSet<String>,
    pub(super) paths: HashSet<String>,
}

/// Why references could not all be collected; the sweep then deletes nothing.
pub(super) type SweepSkipReason = String;

impl AssetReferences {
    fn add_note(&mut self, note: &Note) -> Result<(), SweepSkipReason> {
        if let Some(asset) = &note.asset {
            self.uuids.insert(asset.uuid.clone());
        }
        let inline_paths = inline_asset_references_of(note).ok_or_else(|| {
            format!(
                "PIN-locked note '{}' has no recorded asset references",
                note.id
            )
        })?;
        self.paths.extend(inline_paths);
        Ok(())
    }
}

/// Collect references from live notes, commentary, worlds, and the sync trash. The outer error is
/// an I/O failure; the inner `Err` names a source whose references are unknown.
pub(super) fn collect_every_asset_reference(
    book: &Book,
    references: &mut AssetReferences,
) -> CoreResult<Result<(), SweepSkipReason>> {
    // Rescan first: a note file a sync peer or external editor wrote since the last scan would
    // otherwise be missing from the index, along with its references.
    book.store.refresh()?;
    let notes = book.store.read_all_notes()?;
    let commentary_notes = book.read_all_commentary_notes()?;
    let worlds = book.store.worlds()?;
    // Checked after every read: each records its own part of `load_issues()` and silently omits
    // files that fail to parse, whose references (a broken world's backdrop) are unknown.
    let load_issues = book.store.load_issues();
    if !load_issues.is_empty() {
        let files = load_issues
            .iter()
            .map(|issue| issue.path.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        return Ok(Err(format!(
            "{} file(s) could not be parsed: {files}",
            load_issues.len()
        )));
    }
    for note in notes.iter().chain(commentary_notes.iter()) {
        if let Err(reason) = references.add_note(note) {
            return Ok(Err(reason));
        }
    }
    for world in worlds {
        references.uuids.extend(world.backdrop);
    }
    collect_sync_trash_references(book, references)
}

/// What a sync-trash entry is, judged by the path it was trashed from.
enum TrashedFileKind {
    NoteOrCommentary,
    World,
    /// Assets, sidecars, categories, book metadata: nothing that references an asset.
    CarriesNoAssetReferences,
}

fn trashed_file_kind(original_relative_path: &str) -> TrashedFileKind {
    if !original_relative_path.ends_with(".md") {
        return TrashedFileKind::CarriesNoAssetReferences;
    }
    let first_segment = original_relative_path.split('/').next().unwrap_or_default();
    if first_segment == layout::WORLDS_DIR {
        TrashedFileKind::World
    } else if first_segment == layout::COMMENTARY_DIR {
        TrashedFileKind::NoteOrCommentary
    } else if layout::RESERVED_DIRS.contains(&first_segment)
        || original_relative_path == layout::BOOK_META_FILE
    {
        TrashedFileKind::CarriesNoAssetReferences
    } else {
        TrashedFileKind::NoteOrCommentary
    }
}

/// Notes and worlds a sync pass moved to the sync trash stay recoverable for the deletion delay,
/// so their images must survive with them. Any such entry that cannot be read or parsed stops the
/// sweep until it is fixed or expires.
fn collect_sync_trash_references(
    book: &Book,
    references: &mut AssetReferences,
) -> CoreResult<Result<(), SweepSkipReason>> {
    for entry in list_sync_trash_entries(&book.root)? {
        let kind = trashed_file_kind(&entry.original_relative_path);
        if matches!(kind, TrashedFileKind::CarriesNoAssetReferences) {
            continue;
        }
        let unreadable = |error: String| {
            format!(
                "sync-trash entry {} could not be read: {error}",
                entry.path.display()
            )
        };
        let content = match std::fs::read_to_string(&entry.path) {
            Ok(content) => content,
            Err(error) => return Ok(Err(unreadable(error.to_string()))),
        };
        match kind {
            TrashedFileKind::NoteOrCommentary => {
                let note = match parse_note(&content) {
                    Ok(note) => note,
                    Err(error) => return Ok(Err(unreadable(error.to_string()))),
                };
                if let Err(reason) = references.add_note(&note) {
                    return Ok(Err(reason));
                }
            }
            TrashedFileKind::World => {
                let world = match parse_world_frontmatter(&content) {
                    Ok(world) => world,
                    Err(error) => return Ok(Err(unreadable(error))),
                };
                references.uuids.extend(world.backdrop);
            }
            TrashedFileKind::CarriesNoAssetReferences => {}
        }
    }
    Ok(Ok(()))
}

/// Worlds are frontmatter-only markdown files (same shape `FsNoteStore` writes to `_worlds/`).
fn parse_world_frontmatter(content: &str) -> Result<World, String> {
    let (frontmatter, _body) =
        split_frontmatter(content).ok_or_else(|| "missing frontmatter".to_string())?;
    serde_yaml::from_str(&frontmatter).map_err(|error| error.to_string())
}
