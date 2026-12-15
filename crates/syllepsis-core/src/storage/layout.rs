//! On-disk layout of a book folder (object-types.md "Storage Layout").
//!
//! A book is a directory. Notes are markdown files within it (flat in Phase 1; sorting
//! subfolders are a later enhancement, and because identity lives in frontmatter the path is
//! always disposable). A few underscore-prefixed directories/files are reserved:
//!
//! ```text
//! my-book/
//!   _book.md          book-level metadata (name, language, location, cover, aliases)
//!   _config.yaml      per-book operational config
//!   _categories/      one frontmatter file per category
//!   _commentary/      commentary notes (AI proposals, fact checks)
//!   _worlds/          spatial worlds registry
//!   _crdt/            per-note CRDT sidecars (Phase 4) — synced, not human-edited
//!   _embeddings/      per-note generated embedding sidecars — synced, not human-edited
//!   _sync/            device-local sync bookkeeping (state, actor id) — never synced
//!   _derived/         ephemeral caches (vectors, search index) — gitignored, not synced
//!   _redirects/       {ulid}.json pointers from purged merged notes to their merge target
//!   _review/          duplicate_dismissals/{ulidA}_{ulidB}.json and open_questions/{ulid}.json — synced
//!   _packs/           per-pack import manifests (baselines) — synced, scrubbed on PIN lock
//!   note-*.md         notes (and other object types)
//! ```

use std::path::{Component, Path, PathBuf};

use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;

pub const CATEGORIES_DIR: &str = "_categories";
pub const COMMENTARY_DIR: &str = "_commentary";
pub const WORLDS_DIR: &str = "_worlds";
pub const DERIVED_DIR: &str = "_derived";
pub const EMBEDDINGS_DIR: &str = "_embeddings";
/// Per-note CRDT sidecars (Phase 4). Synced (so other devices can merge) but excluded from the
/// note scan — it holds `{ulid}.crdt` snapshots, not markdown.
pub const CRDT_DIR: &str = "_crdt";
/// Device-local sync bookkeeping (per-provider state, this device's actor id). Never synced and
/// gitignored: it records *this* machine's view of the remote, which is meaningless elsewhere.
pub const SYNC_DIR: &str = "_sync";
/// Per-pack import manifests (baseline hashes + CRDT snapshots). Synced (cloud and git) so every
/// device shares the baselines; scrubbed of a note's snapshots when it is PIN-locked.
pub const PACKS_DIR: &str = "_packs";
/// Under `_sync/` (so never synced and git-ignored): copies of bookkeeping files that could not be
/// read and were about to be overwritten, e.g. `unreadable/_packs/{pack_id}-{ulid}.json`.
pub const UNREADABLE_BACKUP_SUBDIR: &str = "unreadable";
/// `{ulid}.json` redirects for merged notes that were purged from the trash, so links to them
/// still reach the note they were merged into. Synced with the book; holds ids only, no text.
pub const REDIRECTS_DIR: &str = "_redirects";
/// What the user decided, or left to decide, while reviewing: dismissed duplicate pairs and open
/// questions about two notes. Synced with the book, so it holds on every device, and withheld
/// from a git publish as a whole. Dismissals hold ids and hashes only; questions hold text.
pub const REVIEW_DIR: &str = "_review";
/// Subfolder of [`REVIEW_DIR`] holding one file per dismissed duplicate pair.
pub const DUPLICATE_DISMISSALS_SUBDIR: &str = "duplicate_dismissals";
/// Subfolder of [`REVIEW_DIR`] holding one file per open question about two notes.
pub const OPEN_QUESTIONS_SUBDIR: &str = "open_questions";
pub const BOOK_META_FILE: &str = "_book.md";
pub const CONFIG_FILE: &str = "_config.yaml";
/// The book's PIN-lock keycheck payload (salt, Argon2id params, AEAD key-check, hint). Lives at
/// the book root — not `_sync/` — because it must sync to every device (privacy-security.md
/// "PIN-Locked Notes"). Contains no note content and no derivable key material on its own, but
/// the salt+hint are excluded from the book's `.gitignore` and the publish gitignore base so they
/// never reach a public git publish.
pub const PINLOCK_FILE: &str = "_pinlock.json";
/// Sidecar extension for the per-note CRDT snapshot files inside `_crdt/`.
pub const CRDT_EXTENSION: &str = "crdt";
/// Text→coordinate lookup table inside `_worlds/` (spatial-worlds.md). A flat CSV (not
/// frontmatter) so it is spreadsheet-editable; lives beside the per-world `{id}.md` files.
pub const LOCATION_LOOKUP_FILE: &str = "locations.csv";

/// Directories that never contain first-class notes and are skipped when scanning for them.
/// Commentary has explicit child-object APIs instead of participating in the normal note corpus.
pub const RESERVED_DIRS: &[&str] = &[
    CATEGORIES_DIR,
    COMMENTARY_DIR,
    WORLDS_DIR,
    DERIVED_DIR,
    EMBEDDINGS_DIR,
    CRDT_DIR,
    SYNC_DIR,
    PACKS_DIR,
    REDIRECTS_DIR,
    REVIEW_DIR,
];

/// `_categories/` for the given book root.
pub fn categories_dir(root: &Path) -> PathBuf {
    root.join(CATEGORIES_DIR)
}

/// `_commentary/` for the given book root.
pub fn commentary_dir(root: &Path) -> PathBuf {
    root.join(COMMENTARY_DIR)
}

/// `_redirects/{ulid}.json`: the purge-time redirect of a merged note (keyed on the ulid, so it
/// is independent of the note's slug).
pub fn merge_redirect_path(root: &Path, id: &NoteId) -> PathBuf {
    root.join(REDIRECTS_DIR).join(format!("{}.json", id.ulid()))
}

/// `_review/duplicate_dismissals/` for the given book root.
pub fn duplicate_dismissals_dir(root: &Path) -> PathBuf {
    root.join(REVIEW_DIR).join(DUPLICATE_DISMISSALS_SUBDIR)
}

/// `_review/open_questions/` for the given book root.
pub fn open_questions_dir(root: &Path) -> PathBuf {
    root.join(REVIEW_DIR).join(OPEN_QUESTIONS_SUBDIR)
}

/// `_review/duplicate_dismissals/{lower ulid}_{higher ulid}.json`: keyed on the two ulids sorted,
/// so a pair has one file whichever way round it is named (and independent of slugs).
pub fn duplicate_dismissal_path(root: &Path, first: &NoteId, second: &NoteId) -> PathBuf {
    let (lower, higher) = if first.ulid() <= second.ulid() {
        (first.ulid(), second.ulid())
    } else {
        (second.ulid(), first.ulid())
    };
    duplicate_dismissals_dir(root).join(format!("{lower}_{higher}.json"))
}

/// The two ulids named by a dismissal file name (`{ulidA}_{ulidB}.json`), or `None` for any
/// other file name.
pub fn duplicate_dismissal_ulids(file_name: &str) -> Option<(&str, &str)> {
    let (first, second) = file_name.strip_suffix(".json")?.split_once('_')?;
    if first.is_empty() || second.is_empty() || second.contains('_') {
        return None;
    }
    Some((first, second))
}

/// `_worlds/` for the given book root.
pub fn worlds_dir(root: &Path) -> PathBuf {
    root.join(WORLDS_DIR)
}

/// The text→coordinate lookup CSV path (`_worlds/locations.csv`).
pub fn location_lookup_path(root: &Path) -> PathBuf {
    worlds_dir(root).join(LOCATION_LOOKUP_FILE)
}

/// `_derived/` for the given book root (ephemeral, gitignored).
pub fn derived_dir(root: &Path) -> PathBuf {
    root.join(DERIVED_DIR)
}

/// `_embeddings/` for synced per-note embedding records.
pub fn embeddings_dir(root: &Path) -> PathBuf {
    root.join(EMBEDDINGS_DIR)
}

/// Binary embedding sidecar path, keyed by immutable note ULID.
pub fn embedding_sidecar_path(root: &Path, note: &NoteId) -> PathBuf {
    embeddings_dir(root).join(format!("{}.svec", note.ulid()))
}

/// `_crdt/` for the given book root (per-note CRDT sidecars, synced).
pub fn crdt_dir(root: &Path) -> PathBuf {
    root.join(CRDT_DIR)
}

/// `_sync/` for the given book root (device-local sync bookkeeping).
pub fn sync_dir(root: &Path) -> PathBuf {
    root.join(SYNC_DIR)
}

/// `_packs/` for the given book root (per-pack import manifests, synced).
pub fn packs_dir(root: &Path) -> PathBuf {
    root.join(PACKS_DIR)
}

/// `_sync/unreadable/_packs/`: device-local backups of unreadable pack manifests.
pub fn unreadable_pack_manifest_backup_dir(root: &Path) -> PathBuf {
    sync_dir(root)
        .join(UNREADABLE_BACKUP_SUBDIR)
        .join(PACKS_DIR)
}

/// The manifest file for a specific pack: `_packs/{pack_id}.json`.
///
/// `pack_id` comes verbatim out of an imported pack's manifest (attacker-controlled), so it is
/// validated here rather than trusted — a `../` id would otherwise write outside the book.
pub fn pack_manifest_path(root: &Path, pack_id: &str) -> CoreResult<PathBuf> {
    validate_single_path_component_name(pack_id, "pack id")?;
    Ok(packs_dir(root).join(format!("{pack_id}.json")))
}

/// The CRDT sidecar path for a note: `_crdt/{ulid}.crdt`. Keyed on the ulid (not the slug-bearing
/// filename) so a retitle/move of the note never orphans its sidecar — identity is the ulid.
pub fn crdt_sidecar_path(root: &Path, note: &NoteId) -> PathBuf {
    crdt_dir(root).join(format!("{}.{CRDT_EXTENSION}", note.ulid()))
}

/// The book-level metadata file path.
pub fn book_meta_path(root: &Path) -> PathBuf {
    root.join(BOOK_META_FILE)
}

/// The per-book config file path.
pub fn config_path(root: &Path) -> PathBuf {
    root.join(CONFIG_FILE)
}

/// The book's PIN-lock keycheck file path (`_pinlock.json` at book root).
pub fn pinlock_path(root: &Path) -> PathBuf {
    root.join(PINLOCK_FILE)
}

/// Default filename for a note: `{id}.md`. The id is filename-safe on every platform (no
/// colons), so this is a clean default even though the canonical id lives in frontmatter.
pub fn note_filename(id: &NoteId) -> String {
    format!("{}.md", id.as_str())
}

/// CSV companion path for a Table note: `{id}.csv`, lives beside the `.md` file.
pub fn table_companion_csv_path(root: &Path, id: &NoteId) -> PathBuf {
    root.join(format!("{}.csv", id.as_str()))
}

/// Filename for a category file inside `_categories/`.
///
/// Category names arrive from imported packs and remote sync payloads, so the name is validated
/// as a single path component instead of being trusted (see
/// [`validate_single_path_component_name`]).
pub fn category_filename(name: &str) -> CoreResult<String> {
    validate_single_path_component_name(name, "category name")?;
    // Scans skip `._*` as macOS metadata, so such a category would be written and then vanish.
    if is_platform_metadata_file(name) {
        return Err(CoreError::InvalidId(format!(
            "category name cannot start with {APPLEDOUBLE_PREFIX}: {name}"
        )));
    }
    Ok(format!("{name}.md"))
}

/// Filename for a world registry file inside `_worlds/` (`{id}.md`). World ids must be slugs
/// without path-hostile characters; that is *enforced* here rather than assumed, because world
/// records also arrive from imported packs and remote sync payloads.
pub fn world_filename(id: &str) -> CoreResult<String> {
    validate_single_path_component_name(id, "world id")?;
    Ok(format!("{id}.md"))
}

/// Reject a name that cannot safely become one path component under a book directory.
///
/// Contract: returns `Ok(())` only when `name` is non-empty, contains no `/`, and is exactly one
/// [`Component::Normal`] (so not `.`, `..`, absolute, or a Windows drive/`\`-separated path).
/// Otherwise returns [`CoreError::InvalidId`] whose message names `kind` (e.g. `"world id"`), the
/// reason, and the offending name. It never rewrites the name.
///
/// Shared by every `{name}.{ext}` filename builder in this module. Rejection (rather than silent
/// sanitization) is deliberate: rewriting `a/b` and `a-b` into the same filename would map two
/// distinct records onto one file and silently destroy one of the user's notes.
///
/// The check runs the name through [`Path::components`], so it is platform-correct — on Windows a
/// backslash or a `C:` drive prefix is a separator/prefix component and is rejected, while on Unix
/// a backslash is an ordinary character in a filename and stays legal.
pub fn validate_single_path_component_name(name: &str, kind: &str) -> CoreResult<()> {
    let invalid = |reason: &str| {
        Err(CoreError::InvalidId(format!(
            "unsafe {kind} ({reason}): {name}"
        )))
    };
    if name.is_empty() {
        return invalid("empty");
    }
    // `/` is a separator on every platform we target, including Windows, so reject it explicitly
    // even though `Path::components` would only catch it on Unix.
    if name.contains('/') {
        return invalid("path separator");
    }
    let mut components = Path::new(name).components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(_)), None) => Ok(()),
        // `..`/`.` are ParentDir/CurDir; absolute names carry RootDir; a Windows drive spec
        // carries Prefix; anything multi-component embeds a separator.
        _ => invalid("path traversal or separator"),
    }
}

/// True if a directory name is reserved (should be skipped by the note scan).
pub fn is_reserved_dir(name: &str) -> bool {
    RESERVED_DIRS.contains(&name)
}

/// macOS writes an AppleDouble companion `._name` (resource fork, Finder info) beside a file when
/// it copies to a filesystem without extended attributes (FAT/exFAT cards, SMB/WebDAV shares,
/// `tar`/zip archives). It is binary metadata, never a note, so scans skip it rather than
/// reporting it as an unreadable note.
pub const APPLEDOUBLE_PREFIX: &str = "._";

/// True if `name` is operating-system metadata that only looks like a book file.
pub fn is_platform_metadata_file(name: &str) -> bool {
    name.starts_with(APPLEDOUBLE_PREFIX)
}

/// True if a top-level file is a reserved book file (book meta / config / pinlock), not a note.
pub fn is_reserved_file(name: &str) -> bool {
    name == BOOK_META_FILE || name == CONFIG_FILE || name == PINLOCK_FILE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appledouble_companions_are_platform_metadata_but_notes_are_not() {
        assert!(is_platform_metadata_file(
            "._note-a-01kxzaym279kkvscwgv6z40epn.md"
        ));
        assert!(is_platform_metadata_file("._travel.md"));
        assert!(!is_platform_metadata_file(
            "note-a-01kxzaym279kkvscwgv6z40epn.md"
        ));
        assert!(!is_platform_metadata_file("_book.md"));
    }

    #[test]
    fn a_category_name_scans_would_skip_as_appledouble_is_refused() {
        assert!(category_filename("._travel").is_err());
        assert_eq!(category_filename("_travel").unwrap(), "_travel.md");
    }

    #[test]
    fn note_filename_uses_full_id() {
        let id = NoteId::generate("note", "hello world");
        let filename = note_filename(&id);
        assert!(filename.ends_with(".md"));
        assert!(filename.starts_with(id.as_str()));
        assert!(!filename.contains(':'));
    }

    #[test]
    fn reserved_dirs_include_commentary() {
        assert!(is_reserved_dir(CATEGORIES_DIR));
        assert!(is_reserved_dir(DERIVED_DIR));
        assert!(is_reserved_dir(COMMENTARY_DIR));
    }

    #[test]
    fn filename_builders_accept_ordinary_names() {
        assert_eq!(category_filename("electrical").unwrap(), "electrical.md");
        // Legitimate names keep working: spaces, unicode, hyphens, and dots inside a word.
        assert_eq!(
            category_filename("Chapitre 3 — café v1.2").unwrap(),
            "Chapitre 3 — café v1.2.md"
        );
        assert_eq!(world_filename("firstfloor").unwrap(), "firstfloor.md");
        assert!(pack_manifest_path(Path::new("/books/b"), "garden-pack")
            .unwrap()
            .ends_with("_packs/garden-pack.json"));
    }

    #[test]
    fn filename_builders_reject_path_hostile_names() {
        for hostile in [
            "",
            ".",
            "..",
            "../evil",
            "../../etc/passwd",
            "sub/evil",
            "/absolute",
        ] {
            assert!(
                category_filename(hostile).is_err(),
                "category name {hostile:?} must be rejected"
            );
            assert!(
                world_filename(hostile).is_err(),
                "world id {hostile:?} must be rejected"
            );
            assert!(
                pack_manifest_path(Path::new("/books/b"), hostile).is_err(),
                "pack id {hostile:?} must be rejected"
            );
        }
    }
}
