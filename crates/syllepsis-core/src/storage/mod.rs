//! File-based persistence: book folder layout, the note store seam, the id registry, and the
//! `Book` handle that ties them together.

pub mod atomic;
pub mod book;
pub mod config_file;
pub mod layout;
pub mod own_write_ledger;
pub mod registry;
pub mod store;
pub mod store_change_log;

pub use atomic::write_atomic;
pub use book::{Book, BookMetadata};
pub use config_file::{
    config_revision_for_bytes, ConfigReloadOutcome, ConfigUpdateError, ABSENT_CONFIG_REVISION,
};
pub use layout::validate_single_path_component_name;
pub use registry::IdRegistry;
pub use store::{FsNoteStore, NoteLoadIssue, NoteStore};
