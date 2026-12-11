//! The note-file walk behind [`FsNoteStore::refresh`]: which files are notes, and how symlinked
//! folders are handled. Also the per-file reads of the two whole-book scans (`refresh`,
//! `read_all_notes`), which are pure apart from the file read so they can run on worker threads.
//!
//! Symlinked folders are followed (a book may link `Ideas -> ~/Dropbox/Ideas`); dropping them would
//! hide real notes from the index, and managed sync would then treat those notes as remote-only.
//! Each real folder is scanned at most once (tracked by canonical path), so link cycles terminate
//! and a folder reachable twice is not read as a set of duplicate ids. A link to a folder that
//! contains the book (`~`, `/`) is not followed, since it would rescan the whole tree above the
//! book; it is reported as a load issue rather than skipped silently.

use std::collections::HashSet;

use super::*;
use crate::markdown::frontmatter::split_frontmatter;
use crate::parallel::parallel_map_with_worker_count;

/// Minimal frontmatter shape for the index scan — tolerates schema drift in other fields so a
/// single newer/odd note can never lock the whole book out of being indexed.
#[derive(Deserialize)]
struct IdOnly {
    id: NoteId,
}

/// Every note file found by one walk, plus the symlinked folders it refused to follow.
pub(super) struct NoteFileScan {
    pub(super) files: Vec<PathBuf>,
    pub(super) unfollowed_folder_issues: Vec<NoteLoadIssue>,
}

impl FsNoteStore {
    /// Walk the book for note files, skipping reserved dirs and book files.
    pub(super) fn scan_note_files(&self) -> CoreResult<NoteFileScan> {
        let mut scan = NoteFileScan {
            files: Vec::new(),
            unfollowed_folder_issues: Vec::new(),
        };
        if !self.root.exists() {
            return Ok(scan);
        }
        let canonical_root = fs::canonicalize(&self.root)?;
        let mut visited_canonical_dirs = HashSet::new();
        self.collect_note_files(
            &self.root,
            &canonical_root,
            &mut visited_canonical_dirs,
            &mut scan,
        )?;
        Ok(scan)
    }

    fn collect_note_files(
        &self,
        dir: &Path,
        canonical_root: &Path,
        visited_canonical_dirs: &mut HashSet<PathBuf>,
        scan: &mut NoteFileScan,
    ) -> CoreResult<()> {
        if !visited_canonical_dirs.insert(fs::canonicalize(dir)?) {
            return Ok(());
        }
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let name = match path.file_name().and_then(|n| n.to_str()) {
                Some(n) => n.to_string(),
                None => continue,
            };
            // `DirEntry::file_type` does not follow symlinks; `Path::is_dir` does.
            let entry_type = entry.file_type()?;
            let is_folder = entry_type.is_dir() || (entry_type.is_symlink() && path.is_dir());
            if is_folder {
                if layout::is_reserved_dir(&name) {
                    continue;
                }
                if entry_type.is_symlink() {
                    let target = fs::canonicalize(&path)?;
                    if visited_canonical_dirs.contains(&target) {
                        // Already scanned through another path; its notes are indexed once.
                        continue;
                    }
                    if canonical_root.starts_with(&target) {
                        scan.unfollowed_folder_issues.push(NoteLoadIssue {
                            path: self.relative_path(&path),
                            ulid: None,
                            error: format!(
                                "symlinked folder points at {}, which contains the book; it was \
                                 not scanned, so notes reachable only through it are not shown",
                                target.display()
                            ),
                        });
                        continue;
                    }
                }
                self.collect_note_files(&path, canonical_root, visited_canonical_dirs, scan)?;
            } else if path.extension().and_then(|e| e.to_str()) == Some("md") {
                // Skip reserved top-level files (`_book.md`); they are not notes.
                if dir == self.root && layout::is_reserved_file(&name) {
                    continue;
                }
                if layout::is_platform_metadata_file(&name) {
                    continue;
                }
                scan.files.push(path);
            }
        }
        Ok(())
    }
}

impl FsNoteStore {
    /// [`read_frontmatter_id`] for every file, in order, spread over `scan_worker_count` threads.
    pub(super) fn read_frontmatter_ids(
        &self,
        files: &[PathBuf],
    ) -> Vec<CoreResult<Option<NoteId>>> {
        parallel_map_with_worker_count(files, self.scan_worker_count, |path| {
            read_frontmatter_id(path)
        })
    }

    /// [`read_indexed_note`] for every `(ulid, path)`, in order, over `scan_worker_count` threads.
    pub(super) fn read_indexed_notes(
        &self,
        indexed_paths: &[(String, PathBuf)],
    ) -> Vec<IndexedNoteRead> {
        parallel_map_with_worker_count(indexed_paths, self.scan_worker_count, |(_, path)| {
            read_indexed_note(path)
        })
    }
}

/// Read only the frontmatter id of a file (resilient to other fields drifting). `Ok(None)` means
/// the file has no frontmatter block at all; a malformed id (bad YAML or bad id string) is an
/// `Err` so the caller can report *why* the scan skipped the file.
pub(super) fn read_frontmatter_id(path: &Path) -> CoreResult<Option<NoteId>> {
    let content = fs::read_to_string(path)?;
    let Some((frontmatter, _body)) = split_frontmatter(&content) else {
        return Ok(None);
    };
    match serde_yaml::from_str::<IdOnly>(&frontmatter) {
        Ok(parsed) => Ok(Some(parsed.id)),
        Err(error) => Err(error.into()),
    }
}

/// Outcome of reading and parsing one indexed note file in `read_all_notes`.
// Nearly every outcome is `Parsed`, so boxing the note would only add an allocation per note.
#[allow(clippy::large_enum_variant)]
pub(super) enum IndexedNoteRead {
    Parsed(Note),
    /// Removed since the last scan; the caller prunes it from the index.
    FileMissing,
    ParseFailed(CoreError),
    /// Any other I/O failure; the caller fails the whole read.
    ReadFailed(std::io::Error),
}

pub(super) fn read_indexed_note(path: &Path) -> IndexedNoteRead {
    let content = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(error) if error.kind() == ErrorKind::NotFound => return IndexedNoteRead::FileMissing,
        Err(error) => return IndexedNoteRead::ReadFailed(error),
    };
    match frontmatter::parse_note(&content) {
        Ok(note) => IndexedNoteRead::Parsed(note),
        Err(error) => IndexedNoteRead::ParseFailed(error),
    }
}
