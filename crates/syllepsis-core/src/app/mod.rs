//! Application layer: the framework-agnostic command surface and its DTOs. The Tauri shell
//! wraps these as commands; a PWA worker can call them directly.

pub mod book_cover;
pub mod commands;
pub mod commentary;
pub mod dto;
pub mod duplicate_review;
pub mod git;
pub mod image_assets;
pub mod import_batches;
pub mod lifecycle;
pub mod llm;
pub mod merge_redirects;
pub mod note_backlinks;
pub mod note_link_targets;
pub mod notebox_badges;
pub mod open_questions;
pub mod pack;
pub mod pack_manifest;
pub mod pack_manifest_privacy;
pub mod pinlock;
pub mod plugin;
pub mod publish;
pub mod query;
pub mod query_outline;
pub mod query_semantic;
pub mod search;
pub mod search_cache;
pub mod spatial;
pub mod sync;
pub mod tasks;
pub mod text_import;

pub use dto::NoteDto;
