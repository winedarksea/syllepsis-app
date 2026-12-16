//! A **book** is a folder on disk. [`Book`] is the top-level handle the app works through: it
//! owns the note store, the per-book config, the book-level metadata, and the id registry
//! (collision backstop), and exposes the create/fork/save operations the command layer calls.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::config::{Config, SkippedPromptOverrides};
use crate::embeddings::image_source::AssetContentHashCache;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::markdown::frontmatter::{self, split_frontmatter};
use crate::model::metadata::ForkInfo;
use crate::model::{CommentaryMetadata, Note, ObjectType};
use crate::storage::atomic::write_atomic;
use crate::storage::config_file::{config_revision_for_bytes, read_config_on_disk, write_config};
use crate::storage::layout;
use crate::storage::registry::IdRegistry;
use crate::storage::store::{FsNoteStore, NoteStore};

/// Non-fatal diagnostics from opening a book directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookOpenWarning {
    /// Reserved top-level files absent at open time. Existing files are not compared against
    /// defaults, so normal config/schema drift across app versions does not trigger this warning.
    pub missing_reserved_files: Vec<String>,
}

/// Book details that can be shown by the launcher without building the note index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookInspection {
    pub name: String,
    pub open_warning: Option<BookOpenWarning>,
}

impl BookOpenWarning {
    pub fn for_root(root: &Path) -> Option<BookOpenWarning> {
        let missing_reserved_files = [
            (layout::BOOK_META_FILE, layout::book_meta_path(root)),
            (layout::CONFIG_FILE, layout::config_path(root)),
        ]
        .into_iter()
        .filter_map(|(name, path)| (!path.exists()).then(|| name.to_string()))
        .collect::<Vec<_>>();

        (!missing_reserved_files.is_empty()).then_some(BookOpenWarning {
            missing_reserved_files,
        })
    }

    pub fn should_offer_create_here(&self) -> bool {
        self.missing_reserved_files.len() == 2
            && self
                .missing_reserved_files
                .iter()
                .any(|file| file == layout::BOOK_META_FILE)
            && self
                .missing_reserved_files
                .iter()
                .any(|file| file == layout::CONFIG_FILE)
    }
}

/// Book-level metadata stored in `_book.md` (object-types.md "Book-Level Metadata").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookMetadata {
    /// Stable identity used by managed cloud sync to discover the same book across devices.
    #[serde(default = "new_book_id")]
    pub book_id: String,
    pub name: String,
    /// Preferred language (BCP-47-ish); guides LLM features and spell-check.
    #[serde(default = "default_language")]
    pub language: String,
    /// Optional real-world location (e.g. city of construction) for LLM lookups.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    /// Cover emoji icon (see `app::book_cover`, which validates it on write and read).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    /// Friendly display names for opaque identity-provider handles (`handle → alias`).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub author_aliases: std::collections::BTreeMap<String, String>,
    /// `_book.md` keys this build does not know (written by a newer build, a sync peer, or the
    /// user in another editor). Captured on parse and written back verbatim so a save never drops
    /// them; `BTreeMap` keeps their output order stable across rewrites.
    #[serde(
        flatten,
        default,
        skip_serializing_if = "std::collections::BTreeMap::is_empty"
    )]
    pub extra: std::collections::BTreeMap<String, serde_yaml::Value>,
    /// Markdown the user wrote below the `_book.md` frontmatter (a preface, notes to self). Not a
    /// YAML key: `read_book_meta` attaches it and `write_book_meta` writes it back, so a metadata
    /// save never drops it.
    #[serde(skip)]
    pub body: String,
}

fn default_language() -> String {
    "en".to_string()
}

fn new_book_id() -> String {
    ulid::Ulid::new().to_string()
}

impl BookMetadata {
    pub fn new(name: impl Into<String>) -> BookMetadata {
        BookMetadata {
            book_id: new_book_id(),
            name: name.into(),
            language: default_language(),
            location: None,
            cover: None,
            author_aliases: Default::default(),
            extra: Default::default(),
            body: String::new(),
        }
    }
}

pub struct Book {
    pub root: PathBuf,
    pub metadata: BookMetadata,
    pub config: Config,
    pub store: FsNoteStore,
    /// Non-fatal open diagnostics the shell can surface before treating the folder as intentional.
    pub open_warning: Option<BookOpenWarning>,
    /// Machine-local directory holding downloaded ONNX models, shared across books. Runtime-only
    /// (never serialized — it is device-specific, not synced config); the shell sets it from the
    /// OS app-data path. `None` ⇒ no local models; embeddings can still use hashing, while LLM
    /// generation reports a setup error.
    models_root: Option<PathBuf>,
    /// Collision backstop; interior-mutable so book operations can take `&self`.
    registry: Mutex<IdRegistry>,
    /// Digest of the `_config.yaml` bytes `config` was last read from or written as (see
    /// `config_file`); `pub(super)` so that module alone maintains it.
    pub(super) config_revision: String,
    /// Set while `_config.yaml` on disk does not parse (see `config_file`).
    pub(super) config_file_unparseable_reason: Option<String>,
    /// Image content hashes for embedding freshness, kept while files are unchanged.
    pub asset_content_hashes: Arc<AssetContentHashCache>,
}

impl Book {
    /// Read the book metadata and config for launcher display without scanning notes or applying
    /// the migrations that a full open persists. Listing books must not rewrite synced files.
    pub fn inspect(root: impl AsRef<Path>) -> CoreResult<BookInspection> {
        let root = root.as_ref();
        if !root.is_dir() {
            return Err(CoreError::InvalidBook(format!(
                "book path exists and is not a folder: {}",
                root.display()
            )));
        }
        let open_warning = BookOpenWarning::for_root(root);
        let name = read_book_meta(root)?
            .map(|(metadata, _)| metadata.name)
            .unwrap_or_else(|| default_book_name(root));
        // Parse config so malformed books retain the same unavailable status as a full open.
        // `read_config_on_disk` only migrates in memory; unlike `Book::open`, it never writes.
        let _config_on_disk = read_config_on_disk(root)?;
        Ok(BookInspection { name, open_warning })
    }

    /// Create a new, empty book directory with its reserved layout and metadata files.
    pub fn create(root: impl Into<PathBuf>, name: impl Into<String>) -> CoreResult<Book> {
        Self::create_with_metadata(root, BookMetadata::new(name))
    }

    /// Create a new, empty book directory with caller-supplied metadata.
    pub fn create_with_metadata(
        root: impl Into<PathBuf>,
        metadata: BookMetadata,
    ) -> CoreResult<Book> {
        let root = root.into();
        ensure_new_book_root_available(&root)?;
        std::fs::create_dir_all(&root)?;
        std::fs::create_dir_all(layout::categories_dir(&root))?;
        std::fs::create_dir_all(layout::commentary_dir(&root))?;
        std::fs::create_dir_all(layout::worlds_dir(&root))?;
        std::fs::create_dir_all(layout::derived_dir(&root))?;
        std::fs::create_dir_all(layout::embeddings_dir(&root))?;
        std::fs::create_dir_all(layout::crdt_dir(&root))?;
        std::fs::create_dir_all(layout::sync_dir(&root))?;

        let config = Config::default();
        let serialized_metadata = write_book_meta(&root, &metadata)?;
        let serialized_config = write_config(&root, &config, &SkippedPromptOverrides::default())?;
        // Git carries only the human-readable markdown ("public, partial rolling release",
        // platform-infra.md): ephemeral caches, device-local sync state, and the binary CRDT
        // sidecars are all kept out of commits. The cloud-drive SyncProvider still carries `_crdt`.
        std::fs::write(
            root.join(".gitignore"),
            format!(
                "{}/\n{}/\n{}/\n{}/\n{}\n.DS_Store\n",
                layout::DERIVED_DIR,
                layout::EMBEDDINGS_DIR,
                layout::SYNC_DIR,
                layout::CRDT_DIR,
                layout::PINLOCK_FILE
            ),
        )?;

        let store = FsNoteStore::open(&root)?;
        store.record_own_write(
            &layout::book_meta_path(&root),
            serialized_metadata.as_bytes(),
        );
        store.record_own_write(&layout::config_path(&root), serialized_config.as_bytes());
        Ok(Book {
            root,
            metadata,
            config,
            store,
            open_warning: None,
            models_root: None,
            registry: Mutex::new(IdRegistry::default()),
            config_revision: config_revision_for_bytes(Some(serialized_config.as_bytes())),
            config_file_unparseable_reason: None,
            asset_content_hashes: Arc::default(),
        })
    }

    /// Open an existing book, loading metadata/config (defaulting when absent) and building
    /// the id registry from the notes already on disk.
    pub fn open(root: impl Into<PathBuf>) -> CoreResult<Book> {
        let root = root.into();
        let open_warning = BookOpenWarning::for_root(&root);
        let (metadata, should_persist_metadata) = read_book_meta(&root)?
            .unwrap_or_else(|| (BookMetadata::new(default_book_name(&root)), false));
        // Migration writes on open are the app's own: recorded below once the store exists, so
        // the file watcher does not report them as an external book-wide change.
        let mut own_writes_during_open = Vec::new();
        if should_persist_metadata && layout::book_meta_path(&root).exists() {
            let serialized = write_book_meta(&root, &metadata)?;
            own_writes_during_open.push((layout::book_meta_path(&root), serialized));
        }
        let config_on_disk = read_config_on_disk(&root)?;
        let mut config_revision = config_on_disk.revision;
        let config = config_on_disk.config.unwrap_or_default();
        if config_on_disk.migrated {
            let serialized =
                write_config(&root, &config, &config_on_disk.skipped_prompt_overrides)?;
            config_revision = config_revision_for_bytes(Some(serialized.as_bytes()));
            own_writes_during_open.push((layout::config_path(&root), serialized));
        }
        let store = FsNoteStore::open(&root)?;
        for (path, serialized) in &own_writes_during_open {
            store.record_own_write(path, serialized.as_bytes());
        }
        let note_ids = store.note_ids()?;
        // Bad commentary files are skipped and reported via `store.load_issues()`, so one corrupt
        // file in `_commentary/` cannot make the book unopenable.
        let commentary_ids = store
            .read_all_commentary_notes()?
            .into_iter()
            .map(|note| note.id)
            .collect::<Vec<_>>();
        let registry = IdRegistry::from_ids(note_ids.iter().chain(commentary_ids.iter()));
        Ok(Book {
            root,
            metadata,
            config,
            store,
            open_warning,
            models_root: None,
            registry: Mutex::new(registry),
            config_revision,
            config_file_unparseable_reason: None,
            asset_content_hashes: Arc::default(),
        })
    }

    /// Point this book at the machine-local ONNX model directory (builder style). The shell calls
    /// this after open/create with the OS app-data models path; tests that do not need model
    /// execution leave it unset.
    pub fn with_models_root(mut self, models_root: impl Into<PathBuf>) -> Book {
        self.models_root = Some(models_root.into());
        self
    }

    /// The configured local-models directory, if any.
    pub fn models_root(&self) -> Option<&Path> {
        self.models_root.as_deref()
    }

    /// Create, persist, and return a fresh unsorted note with a registry-unique id.
    pub fn new_note(&self, object_type: ObjectType, title: impl Into<String>) -> CoreResult<Note> {
        let note = self.unsaved_note(object_type, title);
        self.store.write_note(&note)?;
        Ok(note)
    }

    /// A fresh unsorted note with a minted id, not written anywhere: the caller fills it in and
    /// saves it once with [`Self::save_note`], so no half-built note ever reaches the disk.
    pub fn unsaved_note(&self, object_type: ObjectType, title: impl Into<String>) -> Note {
        let title = title.into();
        let id = self
            .registry
            .lock()
            .expect("registry poisoned")
            .mint(object_type.id_prefix(), &title);
        let mut note = Note::new(
            object_type,
            title,
            self.config.markdown.dialect_version.clone(),
        );
        note.id = id;
        note
    }

    /// Create, persist, and return a fresh commentary child object under `_commentary/`.
    pub fn new_commentary_note(
        &self,
        title: impl Into<String>,
        commentary: CommentaryMetadata,
    ) -> CoreResult<Note> {
        let note = self.unsaved_commentary_note(title, commentary);
        write_commentary_note_at(&self.root, &note)?;
        Ok(note)
    }

    /// A fresh commentary object with a minted id, not written anywhere. For content that must be
    /// sealed before its first write (commentary of a PIN-locked note): the caller saves it once
    /// with [`Self::save_commentary_note`].
    pub fn unsaved_commentary_note(
        &self,
        title: impl Into<String>,
        commentary: CommentaryMetadata,
    ) -> Note {
        let title = title.into();
        let id = self
            .registry
            .lock()
            .expect("registry poisoned")
            .mint(ObjectType::Commentary.id_prefix(), &title);
        let mut note = Note::new(
            ObjectType::Commentary,
            title,
            self.config.markdown.dialect_version.clone(),
        );
        note.id = id;
        note.commentary = Some(commentary);
        note
    }

    /// Persist an edited commentary object in `_commentary/`.
    pub fn save_commentary_note(&self, note: &Note) -> CoreResult<()> {
        if note.object_type != ObjectType::Commentary {
            return Err(CoreError::InvalidBook(
                "only commentary notes can be saved through save_commentary_note".to_string(),
            ));
        }
        self.registry
            .lock()
            .expect("registry poisoned")
            .register(&note.id);
        write_commentary_note_at(&self.root, note)
    }

    pub fn read_commentary_note(&self, id: &NoteId) -> CoreResult<Note> {
        let path = layout::commentary_dir(&self.root).join(layout::note_filename(id));
        let content =
            std::fs::read_to_string(&path).map_err(|_| CoreError::NotFound(id.to_string()))?;
        frontmatter::parse_note(&content)
    }

    pub fn read_all_commentary_notes(&self) -> CoreResult<Vec<Note>> {
        self.store.read_all_commentary_notes()
    }

    pub fn delete_commentary_note(&self, id: &NoteId) -> CoreResult<()> {
        let path = layout::commentary_dir(&self.root).join(layout::note_filename(id));
        std::fs::remove_file(&path)?;
        let _ = std::fs::remove_file(layout::crdt_sidecar_path(&self.root, id));
        let _ = std::fs::remove_file(layout::embedding_sidecar_path(&self.root, id));
        self.registry.lock().expect("registry poisoned").remove(id);
        Ok(())
    }

    /// Whether any object (note or commentary) in this book already has `id`'s ulid. A caller
    /// adopting a client-minted id checks this so it never reuses another object's identity.
    pub fn identity_is_registered(&self, id: &NoteId) -> bool {
        self.registry
            .lock()
            .expect("registry poisoned")
            .contains(id)
    }

    /// Persist an edited note (registering its id if new, e.g. after an import).
    pub fn save_note(&self, note: &Note) -> CoreResult<()> {
        self.registry
            .lock()
            .expect("registry poisoned")
            .register(&note.id);
        self.store.write_note(note)
    }

    /// Fork a note: mint a new identity, record the lineage, and persist the copy.
    pub fn fork_note(&self, source: &NoteId) -> CoreResult<Note> {
        let mut forked = self.store.read_note(source)?;
        let forked_title = format!("Duplicate of {}", forked.title);
        let new_id = self
            .registry
            .lock()
            .expect("registry poisoned")
            .mint(forked.object_type.id_prefix(), &forked_title);
        let forked_at = Utc::now();
        forked.id = new_id;
        forked.title = forked_title;
        forked.metadata.fork = Some(ForkInfo {
            forked_from: source.clone(),
            forked_at,
            extra: Default::default(),
        });
        forked.metadata.lifecycle.clear_trash_state_for_copy();
        // The copy was neither finished into that follow-up nor created as one.
        forked.metadata.handoff = Default::default();
        forked.metadata.task_history.clear();
        forked.metadata.dates.created = forked_at;
        forked.metadata.dates.updated = forked_at;
        self.save_note(&forked)?;
        Ok(forked)
    }

    /// Permanently remove a note and forget its identity. Also removes the note's CRDT and
    /// embedding sidecars and a Table note's `{id}.csv` companion, so a deletion leaves no orphan
    /// behind. A missing file is fine: most notes have no CSV.
    pub fn delete_note(&self, id: &NoteId) -> CoreResult<()> {
        self.store.delete_note(id)?;
        let _ = std::fs::remove_file(layout::crdt_sidecar_path(&self.root, id));
        let _ = std::fs::remove_file(layout::embedding_sidecar_path(&self.root, id));
        let _ = std::fs::remove_file(layout::table_companion_csv_path(&self.root, id));
        self.registry.lock().expect("registry poisoned").remove(id);
        Ok(())
    }

    /// Persist book metadata changes.
    pub fn save_metadata(&self) -> CoreResult<()> {
        let serialized = write_book_meta(&self.root, &self.metadata)?;
        self.store
            .record_own_write(&layout::book_meta_path(&self.root), serialized.as_bytes());
        Ok(())
    }
}

fn default_book_name(root: &Path) -> String {
    root.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Untitled Book")
        .to_string()
}

fn write_commentary_note_at(root: &Path, note: &Note) -> CoreResult<()> {
    let dir = layout::commentary_dir(root);
    let path = dir.join(layout::note_filename(&note.id));
    write_atomic(&path, frontmatter::serialize_note(note)?.as_bytes())?;
    Ok(())
}

fn ensure_new_book_root_available(root: &Path) -> CoreResult<()> {
    if !root.exists() {
        return Ok(());
    }
    if !root.is_dir() {
        return Err(CoreError::InvalidBook(format!(
            "book path exists and is not a folder: {}",
            root.display()
        )));
    }
    if std::fs::read_dir(root)?.next().is_some() {
        return Err(CoreError::InvalidBook(format!(
            "refusing to create a book in a non-empty folder: {}",
            root.display()
        )));
    }
    Ok(())
}

/// Returns the bytes written, so a caller can record them as its own write.
fn write_book_meta(root: &Path, metadata: &BookMetadata) -> CoreResult<String> {
    let serialized = frontmatter::serialize_frontmatter_document(metadata, &metadata.body)?;
    write_atomic(&layout::book_meta_path(root), serialized.as_bytes())?;
    Ok(serialized)
}

pub(crate) fn read_book_meta(root: &Path) -> CoreResult<Option<(BookMetadata, bool)>> {
    let path = layout::book_meta_path(root);
    if !path.exists() {
        return Ok(None);
    }
    let content = std::fs::read_to_string(path)?;
    let (frontmatter, body) = split_frontmatter(&content).unwrap_or((content, String::new()));
    let had_book_id = frontmatter.contains("book_id:");
    let mut metadata: BookMetadata = serde_yaml::from_str(&frontmatter)?;
    metadata.body = body;
    Ok(Some((metadata, !had_book_id)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_open_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("my-book");
        {
            let book = Book::create(&path, "My Book").unwrap();
            assert_eq!(book.metadata.name, "My Book");
            assert!(layout::categories_dir(&path).exists());
            assert!(path.join(".gitignore").exists());
            assert!(std::fs::read_to_string(path.join(".gitignore"))
                .unwrap()
                .contains(".DS_Store"));
        }
        let reopened = Book::open(&path).unwrap();
        assert_eq!(reopened.metadata.name, "My Book");
        assert_eq!(reopened.config.markdown.dialect_version, "syllepsis_001");
        assert_eq!(reopened.open_warning, None);
    }

    #[test]
    fn inspect_does_not_persist_book_or_config_migrations() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("legacy-book");
        let book = Book::create(&path, "Legacy Book").unwrap();
        drop(book);

        let metadata_path = layout::book_meta_path(&path);
        let metadata = std::fs::read_to_string(&metadata_path).unwrap();
        let legacy_metadata = metadata
            .lines()
            .filter(|line| !line.starts_with("book_id:"))
            .collect::<Vec<_>>()
            .join("\n");
        std::fs::write(&metadata_path, &legacy_metadata).unwrap();

        let config_path = layout::config_path(&path);
        let config = std::fs::read_to_string(&config_path).unwrap();
        let current_model_id = format!("model_id: {}", crate::onnx::manifest::EMBEDDINGGEMMA_ID);
        let legacy_config = config.replace(
            &current_model_id,
            &format!(
                "model_id: {}",
                crate::onnx::manifest::LEGACY_EMBEDDING_MODEL_IDS[0]
            ),
        );
        assert_ne!(legacy_config, config);
        std::fs::write(&config_path, &legacy_config).unwrap();

        let inspection = Book::inspect(&path).unwrap();
        assert_eq!(inspection.name, "Legacy Book");
        assert_eq!(inspection.open_warning, None);
        assert_eq!(
            std::fs::read_to_string(metadata_path).unwrap(),
            legacy_metadata
        );
        assert_eq!(std::fs::read_to_string(config_path).unwrap(), legacy_config);
    }

    #[test]
    fn inspect_ignores_note_files_when_building_launcher_details() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("book");
        let book = Book::create(&path, "Book").unwrap();
        drop(book);

        // A bad commentary directory makes the whole-book scan fail. A launcher read only needs
        // metadata and config, and reports the underlying error later if the user opens the book.
        let commentary = layout::commentary_dir(&path);
        std::fs::remove_dir(&commentary).unwrap();
        std::fs::write(&commentary, "not a directory").unwrap();
        assert!(Book::open(&path).is_err());
        let inspection = Book::inspect(&path).unwrap();
        assert_eq!(inspection.name, "Book");
        assert!(inspection.open_warning.is_none());
    }

    #[test]
    fn open_migrates_every_legacy_embedding_model_id_and_persists_it() {
        for legacy_id in crate::onnx::manifest::LEGACY_EMBEDDING_MODEL_IDS {
            let dir = tempfile::tempdir().unwrap();
            let book = Book::create(dir.path(), "B").unwrap();
            drop(book);

            let config_path = layout::config_path(dir.path());
            let current = format!("model_id: {}", crate::onnx::manifest::EMBEDDINGGEMMA_ID);
            let config_text = std::fs::read_to_string(&config_path).unwrap();
            assert!(config_text.contains(&current));
            std::fs::write(
                &config_path,
                config_text.replace(&current, &format!("model_id: {legacy_id}")),
            )
            .unwrap();

            let opened = Book::open(dir.path()).unwrap();
            assert_eq!(
                opened.config.embedding.model_id,
                crate::onnx::manifest::EMBEDDINGGEMMA_ID
            );
            assert_eq!(opened.config.embedding.matryoshka_dims, Some(256));
            let persisted = std::fs::read_to_string(config_path).unwrap();
            assert!(persisted.contains(&current), "{legacy_id}");
            assert!(!persisted.contains(&format!("model_id: {legacy_id}")));
        }
    }

    #[test]
    fn create_refuses_non_empty_directory() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("existing.txt"), "not a book").unwrap();

        let err = match Book::create(dir.path(), "Downloads") {
            Ok(_) => panic!("non-empty directory should not be initialized"),
            Err(err) => err,
        };
        assert!(err
            .to_string()
            .contains("refusing to create a book in a non-empty folder"));
    }

    #[test]
    fn create_with_metadata_persists_book_details() {
        let dir = tempfile::tempdir().unwrap();
        let mut metadata = BookMetadata::new("Field Notes");
        metadata.language = "es".to_string();
        metadata.location = Some("Chicago".to_string());

        Book::create_with_metadata(dir.path().join("field-notes"), metadata).unwrap();

        let opened = Book::open(dir.path().join("field-notes")).unwrap();
        assert_eq!(opened.metadata.name, "Field Notes");
        assert_eq!(opened.metadata.language, "es");
        assert_eq!(opened.metadata.location.as_deref(), Some("Chicago"));
    }

    #[test]
    fn open_warns_when_book_marker_files_are_missing() {
        let dir = tempfile::tempdir().unwrap();
        let opened = Book::open(dir.path()).unwrap();
        let warning = opened
            .open_warning
            .expect("missing marker files should warn");
        assert_eq!(
            warning.missing_reserved_files,
            vec![layout::BOOK_META_FILE, layout::CONFIG_FILE]
        );
        assert!(warning.should_offer_create_here());
        assert_eq!(
            opened.metadata.name,
            dir.path().file_name().unwrap().to_string_lossy()
        );
    }

    #[test]
    fn open_warns_only_about_absent_marker_files() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            layout::book_meta_path(dir.path()),
            "---\nname: Existing\n---\n",
        )
        .unwrap();

        let opened = Book::open(dir.path()).unwrap();
        let warning = opened.open_warning.expect("missing config should warn");
        assert_eq!(warning.missing_reserved_files, vec![layout::CONFIG_FILE]);
        assert!(!warning.should_offer_create_here());
    }

    #[test]
    fn new_note_is_registered_and_persisted() {
        let dir = tempfile::tempdir().unwrap();
        let book = Book::create(dir.path(), "B").unwrap();
        let note = book.new_note(ObjectType::Note, "hello").unwrap();
        assert_eq!(book.store.read_note(&note.id).unwrap().id, note.id);
    }

    #[test]
    fn fork_creates_new_identity_with_lineage() {
        let dir = tempfile::tempdir().unwrap();
        let book = Book::create(dir.path(), "B").unwrap();
        let mut original = book.new_note(ObjectType::Note, "source").unwrap();
        original.body = "source body".into();
        original.summary = "source summary".into();
        original.categories = vec!["topic".into()];
        original.location = Some("earth/1,2".into());
        original.metadata.authorship.ownership = Some("owner".into());
        original.metadata.lifecycle.exclude_from_search = true;
        original.metadata.kanban.magnitude = Some(3);
        original.metadata.dates.created = chrono::DateTime::<Utc>::UNIX_EPOCH;
        original.metadata.dates.updated = chrono::DateTime::<Utc>::UNIX_EPOCH;
        book.save_note(&original).unwrap();

        let forked = book.fork_note(&original.id).unwrap();

        assert_ne!(forked.id.ulid(), original.id.ulid());
        assert_eq!(forked.title, "Duplicate of source");
        assert_eq!(forked.body, original.body);
        assert_eq!(forked.summary, original.summary);
        assert_eq!(forked.categories, original.categories);
        assert_eq!(forked.location, original.location);
        assert_eq!(
            forked.metadata.authorship.ownership,
            original.metadata.authorship.ownership
        );
        assert_eq!(
            forked.metadata.lifecycle.exclude_from_search,
            original.metadata.lifecycle.exclude_from_search
        );
        assert_eq!(forked.metadata.kanban, original.metadata.kanban);
        assert_eq!(
            forked.metadata.fork.as_ref().unwrap().forked_from,
            original.id
        );
        assert_ne!(
            forked.metadata.dates.created,
            original.metadata.dates.created
        );
        assert_eq!(forked.metadata.dates.created, forked.metadata.dates.updated);
        assert_eq!(book.store.read_note(&forked.id).unwrap().id, forked.id);
    }
}
