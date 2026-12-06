//! Skip-and-report scans of the flat frontmatter folders (`_categories/`, `_commentary/`, `_worlds/`).
//!
//! Mirrors `read_all_notes`: one unreadable or unparseable file is recorded as a
//! [`NoteLoadIssue`] (surfaced through `load_issues` and the UI's load-issues banner) and left
//! untouched on disk, instead of a `?` that would make the whole book or view unopenable.

use super::*;

/// Parse every `*.md` file directly in `dir` with `parse`, collecting failures as load issues.
/// A missing `dir` is empty; only failing to list `dir` itself is an error.
pub(super) fn scan_frontmatter_files<T>(
    store: &FsNoteStore,
    dir: &Path,
    parse: impl Fn(&str) -> CoreResult<T>,
) -> CoreResult<(Vec<T>, Vec<NoteLoadIssue>)> {
    let mut parsed = Vec::new();
    let mut issues = Vec::new();
    if !dir.exists() {
        return Ok((parsed, issues));
    }
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }
        let outcome = fs::read_to_string(&path)
            .map_err(CoreError::from)
            .and_then(|content| parse(&content));
        match outcome {
            Ok(value) => parsed.push(value),
            Err(error) => issues.push(NoteLoadIssue {
                path: store.relative_path(&path),
                ulid: None,
                error: error.to_string(),
            }),
        }
    }
    Ok((parsed, issues))
}

impl FsNoteStore {
    /// How many `_worlds/` files failed to load on the last `worlds()` scan.
    pub fn world_scan_issue_count(&self) -> usize {
        self.world_scan_issues
            .read()
            .expect("world_scan_issues lock poisoned")
            .len()
    }

    /// Every commentary object in `_commentary/`. Files that fail to load are skipped and
    /// reported via [`load_issues`](Self::load_issues); files of another object type are ignored.
    pub fn read_all_commentary_notes(&self) -> CoreResult<Vec<Note>> {
        let (notes, issues) = scan_frontmatter_files(
            self,
            &layout::commentary_dir(&self.root),
            frontmatter::parse_note,
        )?;
        *self
            .commentary_scan_issues
            .write()
            .expect("commentary_scan_issues lock poisoned") = issues;
        Ok(notes
            .into_iter()
            .filter(|note| note.object_type == crate::model::ObjectType::Commentary)
            .collect())
    }
}
