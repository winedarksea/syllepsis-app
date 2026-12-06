//! The note/category persistence seam.
//!
//! [`NoteStore`] is the trait the rest of the crate depends on; [`FsNoteStore`] is the
//! native-filesystem implementation. A future PWA build supplies an OPFS implementation of
//! the same trait without the rest of the app caring (platform-infra.md).
//!
//! Lookups resolve on the **ulid**, never the filename: `FsNoteStore` keeps a `ulid → path`
//! index built by reading each file's frontmatter id. This is what lets a note be renamed or
//! moved externally (changing its filename) without losing identity — the canonical id lives
//! in frontmatter, and the index re-points to wherever the file now is on the next refresh.

use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::markdown::frontmatter::{self, split_frontmatter};
use crate::model::{Category, Note, World};
use crate::spatial::LocationLookup;
use crate::storage::atomic::write_atomic;
use crate::storage::layout;

/// A note file that could not be loaded during a scan (bad frontmatter, unparseable id, etc).
/// The underlying file is never touched — this is reporting only, so a corrupt file can never be
/// mistaken for a deleted one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteLoadIssue {
    /// Book-relative path (forward-slash separated) of the offending file.
    pub path: String,
    /// The note's id, if the frontmatter id field itself could be parsed.
    pub ulid: Option<String>,
    /// Human-readable description of what went wrong.
    pub error: String,
}

/// Persistence operations for one book's notes and categories.
pub trait NoteStore {
    fn note_ids(&self) -> CoreResult<Vec<NoteId>>;
    fn read_note(&self, id: &NoteId) -> CoreResult<Note>;
    fn write_note(&self, note: &Note) -> CoreResult<()>;
    fn delete_note(&self, id: &NoteId) -> CoreResult<()>;
    fn read_all_notes(&self) -> CoreResult<Vec<Note>>;

    fn categories(&self) -> CoreResult<Vec<Category>>;
    fn read_category(&self, name: &str) -> CoreResult<Category>;
    fn write_category(&self, category: &Category) -> CoreResult<()>;
    fn delete_category(&self, name: &str) -> CoreResult<()>;

    /// User-defined worlds stored under `_worlds/` (the implicit `earth` world is *not* persisted;
    /// the [`WorldRegistry`](crate::spatial::WorldRegistry) adds it).
    fn worlds(&self) -> CoreResult<Vec<World>>;
    fn write_world(&self, world: &World) -> CoreResult<()>;
    fn delete_world(&self, id: &str) -> CoreResult<()>;

    /// The text→coordinate lookup table (`_worlds/locations.csv`); an empty table when absent.
    fn read_location_lookup(&self) -> CoreResult<LocationLookup>;
    fn write_location_lookup(&self, lookup: &LocationLookup) -> CoreResult<()>;
}

/// Minimal frontmatter shape for the index scan — tolerates schema drift in other fields so a
/// single newer/odd note can never lock the whole book out of being indexed.
#[derive(Deserialize)]
struct IdOnly {
    id: NoteId,
}

/// One `index` entry: the full id last read from (or written to) the file's frontmatter, kept so
/// ids can be listed without re-parsing files whose bodies may not parse.
struct IndexedNoteFile {
    id: NoteId,
    path: PathBuf,
}

pub struct FsNoteStore {
    root: PathBuf,
    /// ulid → indexed note file. Interior-mutable so the trait can take `&self`.
    index: RwLock<HashMap<String, IndexedNoteFile>>,
    /// Files whose frontmatter id could not be read on the last `refresh()` (so they never made
    /// it into `index`). Reporting only: nothing in this module ever deletes, moves, or de-indexes
    /// a file because it appears here.
    id_scan_issues: RwLock<Vec<NoteLoadIssue>>,
    /// Indexed files whose full body failed to parse on the last `read_all_notes()`.
    parse_issues: RwLock<Vec<NoteLoadIssue>>,
    /// ulid → every file carrying that id, for ids found in more than one file on the last
    /// `refresh()`. These ids are kept out of `index` so neither copy can silently win; every
    /// per-id operation refuses until the user removes the extra copies.
    duplicate_note_files: RwLock<HashMap<String, DuplicatedNoteFiles>>,
    /// `_categories/` files that failed to load on the last `categories()` scan.
    category_scan_issues: RwLock<Vec<NoteLoadIssue>>,
    /// `_commentary/` files that failed to load on the last `read_all_commentary_notes()` scan.
    commentary_scan_issues: RwLock<Vec<NoteLoadIssue>>,
}

impl FsNoteStore {
    /// Open a store rooted at `root`, building the id index from the files already present.
    pub fn open(root: impl Into<PathBuf>) -> CoreResult<FsNoteStore> {
        let store = FsNoteStore {
            root: root.into(),
            index: RwLock::new(HashMap::new()),
            id_scan_issues: RwLock::new(Vec::new()),
            parse_issues: RwLock::new(Vec::new()),
            duplicate_note_files: RwLock::new(HashMap::new()),
            category_scan_issues: RwLock::new(Vec::new()),
            commentary_scan_issues: RwLock::new(Vec::new()),
        };
        store.refresh()?;
        Ok(store)
    }

    /// Rebuild the ulid → path index by scanning the book directory. Call after an external
    /// sync pulls in changes. Files whose frontmatter id cannot be parsed are recorded as a
    /// [`NoteLoadIssue`] (surfaced via [`load_issues`](Self::load_issues)) rather than failing
    /// the whole scan; so is an id found in more than one file (see `duplicate_note_files`).
    pub fn refresh(&self) -> CoreResult<()> {
        let mut files = Vec::new();
        collect_note_files(&self.root, &self.root, &mut files)?;

        let mut files_by_ulid: HashMap<String, DuplicatedNoteFiles> = HashMap::new();
        let mut issues = Vec::new();
        for path in files {
            match read_frontmatter_id(&path) {
                Ok(Some(id)) => {
                    files_by_ulid
                        .entry(id.ulid().to_string())
                        .or_insert_with(|| DuplicatedNoteFiles {
                            id,
                            paths: Vec::new(),
                        })
                        .paths
                        .push(path);
                }
                Ok(None) => issues.push(NoteLoadIssue {
                    path: self.relative_path(&path),
                    ulid: None,
                    error: "missing frontmatter".to_string(),
                }),
                Err(error) => issues.push(NoteLoadIssue {
                    path: self.relative_path(&path),
                    ulid: None,
                    error: error.to_string(),
                }),
            }
        }
        let (index, duplicates) = split_unique_and_duplicated_ids(files_by_ulid);
        *self.index.write().expect("index lock poisoned") = index;
        *self
            .duplicate_note_files
            .write()
            .expect("duplicate_note_files lock poisoned") = duplicates;
        *self
            .id_scan_issues
            .write()
            .expect("id_scan_issues lock poisoned") = issues;
        Ok(())
    }

    /// Files that could not be loaded on the last scan (bad frontmatter, unparseable id or body,
    /// duplicate ids, bad category/commentary files). The underlying files are left untouched.
    pub fn load_issues(&self) -> Vec<NoteLoadIssue> {
        let mut issues = Vec::new();
        for issue_list in [
            &self.id_scan_issues,
            &self.parse_issues,
            &self.category_scan_issues,
            &self.commentary_scan_issues,
        ] {
            issues.extend(
                issue_list
                    .read()
                    .expect("load issue lock poisoned")
                    .iter()
                    .cloned(),
            );
        }
        issues.extend(self.duplicate_id_load_issues());
        issues
    }

    pub(super) fn relative_path(&self, path: &Path) -> String {
        path.strip_prefix(&self.root)
            .map(|rel| {
                rel.components()
                    .filter_map(|c| c.as_os_str().to_str())
                    .collect::<Vec<_>>()
                    .join("/")
            })
            .unwrap_or_else(|_| path.display().to_string())
    }

    /// Book-relative, `/`-separated path of the file currently holding note `id`, if indexed. Used
    /// where the real location matters more than the default `{id}.md` (git exclusion).
    pub fn note_relative_path(&self, id: &NoteId) -> Option<String> {
        self.path_for(id).map(|path| self.relative_path(&path))
    }

    fn path_for(&self, id: &NoteId) -> Option<PathBuf> {
        self.index
            .read()
            .expect("index lock poisoned")
            .get(id.ulid())
            .map(|entry| entry.path.clone())
    }
}

#[path = "store_lookup.rs"]
mod lookup;

#[path = "store_duplicates.rs"]
mod duplicates;
use duplicates::{split_unique_and_duplicated_ids, DuplicatedNoteFiles};

#[path = "store_skipped_files.rs"]
mod skipped_files;
use skipped_files::scan_frontmatter_files;

impl NoteStore for FsNoteStore {
    fn note_ids(&self) -> CoreResult<Vec<NoteId>> {
        self.read_all_notes()
            .map(|notes| notes.into_iter().map(|n| n.id).collect())
    }

    fn read_note(&self, id: &NoteId) -> CoreResult<Note> {
        let content = self
            .read_note_content_if_exists(id)?
            .ok_or_else(|| CoreError::NotFound(id.to_string()))?;
        frontmatter::parse_note(&content)
    }

    fn write_note(&self, note: &Note) -> CoreResult<()> {
        // Saving into either copy of a duplicated id would overwrite the other's content.
        self.refuse_duplicated_id(&note.id)?;
        let ulid = note.id.ulid().to_string();
        let existing = self.path_for(&note.id);
        // Preserve the note's directory (e.g. a sorting subfolder); only the filename tracks
        // the current slug.
        let dir = existing
            .as_ref()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| self.root.clone());
        fs::create_dir_all(&dir)?;
        let target = dir.join(layout::note_filename(&note.id));

        write_atomic(&target, frontmatter::serialize_note(note)?.as_bytes())?;
        // If the slug changed, the old filename is stale — remove it so there is one file. A
        // path-string difference alone is not enough: see `refers_to_same_file`.
        if let Some(old) = existing {
            if old != target && !refers_to_same_file(&old, &target) {
                let _ = fs::remove_file(old);
            }
        }
        self.index.write().expect("index lock poisoned").insert(
            ulid,
            IndexedNoteFile {
                id: note.id.clone(),
                path: target,
            },
        );
        Ok(())
    }

    fn delete_note(&self, id: &NoteId) -> CoreResult<()> {
        // Removing one copy would leave the other to resurrect the note on the next scan.
        self.refuse_duplicated_id(id)?;
        let path = self
            .path_for(id)
            .ok_or_else(|| CoreError::NotFound(id.to_string()))?;
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        self.index
            .write()
            .expect("index lock poisoned")
            .remove(id.ulid());
        Ok(())
    }

    fn read_all_notes(&self) -> CoreResult<Vec<Note>> {
        let indexed_paths: Vec<(String, PathBuf)> = self
            .index
            .read()
            .expect("index lock poisoned")
            .iter()
            .map(|(ulid, entry)| (ulid.clone(), entry.path.clone()))
            .collect();
        let mut notes = Vec::with_capacity(indexed_paths.len());
        let mut missing_ulids = Vec::new();
        let mut parse_issues = Vec::new();
        for (ulid, path) in indexed_paths {
            let content = match fs::read_to_string(&path) {
                Ok(content) => content,
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    missing_ulids.push(ulid);
                    continue;
                }
                Err(error) => return Err(error.into()),
            };
            // A corrupt note (bad frontmatter, bad enum/date field, etc) must never take the
            // whole book down: report it and leave the file untouched, don't propagate `?`.
            match frontmatter::parse_note(&content) {
                Ok(note) => notes.push(note),
                Err(error) => parse_issues.push(NoteLoadIssue {
                    path: self.relative_path(&path),
                    ulid: Some(ulid),
                    error: error.to_string(),
                }),
            }
        }
        if !missing_ulids.is_empty() {
            let mut index = self.index.write().expect("index lock poisoned");
            for ulid in missing_ulids {
                index.remove(&ulid);
            }
        }
        *self
            .parse_issues
            .write()
            .expect("parse_issues lock poisoned") = parse_issues;
        Ok(notes)
    }

    fn categories(&self) -> CoreResult<Vec<Category>> {
        // One bad category file must not take the whole category view down: skip and report it.
        let (categories, issues) =
            scan_frontmatter_files(self, &layout::categories_dir(&self.root), parse_category)?;
        *self
            .category_scan_issues
            .write()
            .expect("category_scan_issues lock poisoned") = issues;
        Ok(categories)
    }

    fn read_category(&self, name: &str) -> CoreResult<Category> {
        // Validated on the read path too, not just the write path: a hostile name reaching a read
        // would otherwise let a caller slurp arbitrary files from outside the book.
        let path = layout::categories_dir(&self.root).join(layout::category_filename(name)?);
        let content = fs::read_to_string(&path).map_err(|error| {
            if error.kind() == ErrorKind::NotFound {
                CoreError::NotFound(name.to_string())
            } else {
                error.into()
            }
        })?;
        parse_category(&content)
    }

    fn write_category(&self, category: &Category) -> CoreResult<()> {
        // Validate before `create_dir_all` so a hostile name cannot even create directories.
        let filename = layout::category_filename(&category.name)?;
        let dir = layout::categories_dir(&self.root);
        fs::create_dir_all(&dir)?;
        let path = dir.join(filename);
        write_atomic(&path, serialize_category(category)?.as_bytes())?;
        Ok(())
    }

    fn delete_category(&self, name: &str) -> CoreResult<()> {
        let path = layout::categories_dir(&self.root).join(layout::category_filename(name)?);
        fs::remove_file(&path)?;
        Ok(())
    }

    fn worlds(&self) -> CoreResult<Vec<World>> {
        let dir = layout::worlds_dir(&self.root);
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut worlds = Vec::new();
        for entry in fs::read_dir(&dir)? {
            let path = entry?.path();
            // Skip the lookup CSV (and any non-markdown) — only `{id}.md` files are worlds.
            if path.extension().and_then(|e| e.to_str()) == Some("md") {
                let content = fs::read_to_string(&path)?;
                worlds.push(parse_world(&content)?);
            }
        }
        Ok(worlds)
    }

    fn write_world(&self, world: &World) -> CoreResult<()> {
        let filename = layout::world_filename(&world.id)?;
        let dir = layout::worlds_dir(&self.root);
        fs::create_dir_all(&dir)?;
        let path = dir.join(filename);
        write_atomic(&path, serialize_world(world)?.as_bytes())?;
        Ok(())
    }

    fn delete_world(&self, id: &str) -> CoreResult<()> {
        let path = layout::worlds_dir(&self.root).join(layout::world_filename(id)?);
        fs::remove_file(&path)?;
        Ok(())
    }

    fn read_location_lookup(&self) -> CoreResult<LocationLookup> {
        let path = layout::location_lookup_path(&self.root);
        if !path.exists() {
            return Ok(LocationLookup::new());
        }
        LocationLookup::from_csv(&fs::read_to_string(&path)?)
    }

    fn write_location_lookup(&self, lookup: &LocationLookup) -> CoreResult<()> {
        let dir = layout::worlds_dir(&self.root);
        fs::create_dir_all(&dir)?;
        write_atomic(
            &layout::location_lookup_path(&self.root),
            lookup.to_csv().as_bytes(),
        )?;
        Ok(())
    }
}

/// True when two paths name the same underlying file, so a stale-filename cleanup can be skipped.
///
/// This exists because case-insensitive filesystems (APFS by default, NTFS) resolve
/// `Note-01hq….md` and `note-01hq….md` to one file. When an external tool or sync round-trip
/// re-cases a note's filename, `write_note` targets the canonical spelling and would then "clean
/// up" the old spelling — deleting the note it just wrote. Comparing canonicalized paths catches
/// that, since the OS resolves both spellings to the real on-disk entry.
///
/// The comparison deliberately errs toward "same file": a false positive only leaves a stale
/// duplicate behind, while a false negative loses the note.
fn refers_to_same_file(left: &Path, right: &Path) -> bool {
    match (left.canonicalize(), right.canonicalize()) {
        (Ok(left), Ok(right)) => left == right,
        // Canonicalization needs the path to exist. If it doesn't, a case-insensitive name
        // comparison is the best remaining signal — and when the old path is genuinely gone the
        // skipped removal would have been a no-op anyway.
        _ => paths_equal_ignoring_case(left, right),
    }
}

fn paths_equal_ignoring_case(left: &Path, right: &Path) -> bool {
    left.as_os_str().to_string_lossy().to_lowercase()
        == right.as_os_str().to_string_lossy().to_lowercase()
}

/// Read only the frontmatter id of a file (resilient to other fields drifting). `Ok(None)` means
/// the file has no frontmatter block at all; a malformed id (bad YAML or bad id string) is an
/// `Err` so the caller can report *why* the scan skipped the file.
fn read_frontmatter_id(path: &Path) -> CoreResult<Option<NoteId>> {
    let content = fs::read_to_string(path)?;
    let Some((frontmatter, _body)) = split_frontmatter(&content) else {
        return Ok(None);
    };
    match serde_yaml::from_str::<IdOnly>(&frontmatter) {
        Ok(parsed) => Ok(Some(parsed.id)),
        Err(error) => Err(error.into()),
    }
}

/// Recursively collect note files under `dir`, skipping reserved dirs and book files.
///
/// Symlinked directories are not followed: a link back to an ancestor would otherwise recurse
/// until the OS refuses the path, collecting every note once per level (which then reads as a
/// duplicate id). Symlinked note *files* are still collected.
fn collect_note_files(dir: &Path, root: &Path, out: &mut Vec<PathBuf>) -> CoreResult<()> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = match path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n.to_string(),
            None => continue,
        };
        // `DirEntry::file_type` does not follow symlinks, unlike `Path::is_dir`.
        let entry_type = entry.file_type()?;
        if entry_type.is_symlink() && path.is_dir() {
            continue;
        }
        if entry_type.is_dir() {
            if !layout::is_reserved_dir(&name) {
                collect_note_files(&path, root, out)?;
            }
        } else if path.extension().and_then(|e| e.to_str()) == Some("md") {
            // Skip reserved top-level files (`_book.md`); they are not notes.
            if dir == root && layout::is_reserved_file(&name) {
                continue;
            }
            out.push(path);
        }
    }
    Ok(())
}

/// Categories are stored as frontmatter-only markdown files.
fn serialize_category(category: &Category) -> CoreResult<String> {
    let yaml = serde_yaml::to_string(category)?;
    Ok(format!("---\n{yaml}---\n"))
}

fn parse_category(content: &str) -> CoreResult<Category> {
    let (frontmatter, _body) = split_frontmatter(content)
        .ok_or_else(|| CoreError::parse("category file", "missing frontmatter"))?;
    let mut category: Category = serde_yaml::from_str(&frontmatter)?;
    // Single migration boundary for categories (mirrors `frontmatter::parse_note`).
    category.normalize();
    Ok(category)
}

/// Worlds, like categories, are stored as frontmatter-only markdown files in `_worlds/`.
fn serialize_world(world: &World) -> CoreResult<String> {
    let yaml = serde_yaml::to_string(world)?;
    Ok(format!("---\n{yaml}---\n"))
}

fn parse_world(content: &str) -> CoreResult<World> {
    let (frontmatter, _body) = split_frontmatter(content)
        .ok_or_else(|| CoreError::parse("world file", "missing frontmatter"))?;
    Ok(serde_yaml::from_str(&frontmatter)?)
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "store_tests_duplicates.rs"]
mod tests_duplicates;

#[cfg(test)]
#[path = "store_tests_skipped_files.rs"]
mod tests_skipped_files;
