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
        let is_platform_metadata = path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(layout::is_platform_metadata_file);
        if is_platform_metadata {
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

/// A skipped world file is invisible to `worlds()`, so a create or update that reuses its id would
/// silently replace the user's unreadable file. Refuse when the file is unreadable at write time
/// (a missing file is fine); this is a check, not a lock against concurrent writers.
pub(super) fn refuse_to_overwrite_unreadable_world_file(path: &Path) -> CoreResult<()> {
    let content = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    parse_world(&content).map(|_| ()).map_err(|error| {
        CoreError::InvalidBook(format!(
            "refusing to overwrite world file '{}' that cannot be read ({error}); fix or remove it \
             first",
            path.display()
        ))
    })
}

/// Same guard for categories: a skipped category file is invisible to `categories()`, and its
/// lost `hidden` / `exclude_*` flags would make a private category publishable and committable.
pub(super) fn refuse_to_overwrite_unreadable_category_file(path: &Path) -> CoreResult<()> {
    let content = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    parse_category(&content).map(|_| ()).map_err(|error| {
        CoreError::InvalidBook(format!(
            "refusing to overwrite category file '{}' that cannot be read ({error}); fix or remove \
             it first",
            path.display()
        ))
    })
}

fn cloned_issues(issue_list: &RwLock<Vec<NoteLoadIssue>>) -> Vec<NoteLoadIssue> {
    issue_list.read().expect("load issue lock poisoned").clone()
}

impl FsNoteStore {
    /// Files that could not be loaded on the last scan (bad frontmatter, unparseable id or body,
    /// duplicate ids, bad category/commentary/world files). The underlying files are left untouched.
    pub fn load_issues(&self) -> Vec<NoteLoadIssue> {
        let mut issues = self.load_issues_excluding_worlds();
        issues.extend(cloned_issues(&self.world_scan_issues));
        issues
    }

    /// [`load_issues`](Self::load_issues) minus `_worlds/` files. For guards whose subject (notes,
    /// commentary, categories) a world never references, so a broken world must not block them.
    pub fn load_issues_excluding_worlds(&self) -> Vec<NoteLoadIssue> {
        let mut issues = Vec::new();
        for issue_list in [
            &self.id_scan_issues,
            &self.parse_issues,
            &self.category_scan_issues,
            &self.commentary_scan_issues,
        ] {
            issues.extend(cloned_issues(issue_list));
        }
        issues.extend(self.duplicate_id_load_issues());
        issues
    }

    /// Note files the last scans could not load (unparseable id, a duplicated id, or
    /// frontmatter/body that failed to parse in the last `read_all_notes`). Callers that act on
    /// "every note" use this to say what they could not see instead of silently missing them.
    pub fn unreadable_note_file_count(&self) -> usize {
        cloned_issues(&self.id_scan_issues).len()
            + cloned_issues(&self.parse_issues).len()
            + self.duplicate_id_load_issues().len()
    }

    /// Book-relative paths of `_categories/` files skipped on the last `categories()` scan.
    pub fn category_scan_issue_paths(&self) -> Vec<String> {
        cloned_issues(&self.category_scan_issues)
            .into_iter()
            .map(|issue| issue.path)
            .collect()
    }

    /// Book-relative paths of `_commentary/` and `_worlds/` files skipped on their last scan.
    pub fn commentary_and_world_scan_issue_paths(&self) -> Vec<String> {
        [&self.commentary_scan_issues, &self.world_scan_issues]
            .into_iter()
            .flat_map(cloned_issues)
            .map(|issue| issue.path)
            .collect()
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
