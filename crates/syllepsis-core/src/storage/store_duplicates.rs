//! Duplicate note ids: two or more files whose frontmatter carries the same ulid (sync conflict
//! copies, Finder "copy" duplicates, a note copied between subfolders).
//!
//! Policy: neither copy wins. A duplicated id is kept out of the index, reported as one load
//! issue per file (each naming every copy), and `read_note`, `write_note` and `delete_note` refuse
//! it with a non-`NotFound` error. Picking one copy would let a save overwrite the other's content
//! and a delete leave the other to resurrect the note; reporting it as absent would invite callers
//! to recreate it over one of the copies. The id is still listed by
//! `indexed_note_ids_including_unparseable`, because the note does exist.

use super::*;

/// Every file found carrying one ulid on the last scan.
pub(super) struct DuplicatedNoteFiles {
    pub(super) id: NoteId,
    /// Sorted, so issue text and the refusal message are stable across scans.
    pub(super) paths: Vec<PathBuf>,
}

/// Split a scan's `ulid → files` map into the index (ids in exactly one file) and the
/// duplicated ids (ids in two or more files).
pub(super) fn split_unique_and_duplicated_ids(
    files_by_ulid: HashMap<String, DuplicatedNoteFiles>,
) -> (
    HashMap<String, IndexedNoteFile>,
    HashMap<String, DuplicatedNoteFiles>,
) {
    let mut index = HashMap::with_capacity(files_by_ulid.len());
    let mut duplicates = HashMap::new();
    for (ulid, mut files) in files_by_ulid {
        if files.paths.len() == 1 {
            let path = files.paths.pop().expect("length checked above");
            index.insert(ulid, IndexedNoteFile { id: files.id, path });
        } else {
            files.paths.sort();
            duplicates.insert(ulid, files);
        }
    }
    (index, duplicates)
}

impl FsNoteStore {
    /// `Err` when `id` was found in more than one file on the last scan.
    pub(super) fn refuse_duplicated_id(&self, id: &NoteId) -> CoreResult<()> {
        let duplicates = self
            .duplicate_note_files
            .read()
            .expect("duplicate_note_files lock poisoned");
        match duplicates.get(id.ulid()) {
            None => Ok(()),
            Some(files) => Err(CoreError::InvalidBook(format!(
                "note {} exists in more than one file ({}); keep one copy and rename or remove \
                 the others before opening, saving or deleting it",
                files.id,
                self.joined_relative_paths(&files.paths)
            ))),
        }
    }

    /// Ids found in more than one file, so listing callers still know the note exists.
    pub(super) fn duplicated_note_ids(&self) -> Vec<NoteId> {
        self.duplicate_note_files
            .read()
            .expect("duplicate_note_files lock poisoned")
            .values()
            .map(|files| files.id.clone())
            .collect()
    }

    /// One issue per file of each duplicated id; each issue names every copy so the user can
    /// find and resolve them from any one entry.
    pub(super) fn duplicate_id_load_issues(&self) -> Vec<NoteLoadIssue> {
        let duplicates = self
            .duplicate_note_files
            .read()
            .expect("duplicate_note_files lock poisoned");
        let mut issues = Vec::new();
        for (ulid, files) in duplicates.iter() {
            let error = format!(
                "duplicate note id {}: the same id is in {}; keep one copy and rename or remove \
                 the others",
                files.id,
                self.joined_relative_paths(&files.paths)
            );
            issues.extend(files.paths.iter().map(|path| NoteLoadIssue {
                path: self.relative_path(path),
                ulid: Some(ulid.clone()),
                error: error.clone(),
            }));
        }
        issues.sort_by(|left, right| left.path.cmp(&right.path));
        issues
    }

    fn joined_relative_paths(&self, paths: &[PathBuf]) -> String {
        paths
            .iter()
            .map(|path| self.relative_path(path))
            .collect::<Vec<_>>()
            .join(", ")
    }
}
