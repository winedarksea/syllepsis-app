//! The application command surface: framework-agnostic operations over a [`Book`].
//!
//! These are the functions the Tauri shell will expose as `#[tauri::command]` wrappers (and a
//! PWA worker can call directly). Keeping the logic here — not in the Tauri layer — means it
//! is unit-testable without a running app and shared across delivery targets (platform-infra.md
//! "share as much code as possible").

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::LazyLock;

use crate::app::dto::NoteDto;
use crate::app::search::category_privacy_flags;
use crate::crdt::CrdtBackend as _;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::markdown::dialect;
use crate::model::classification::Priority;
use crate::model::metadata::{FlexDate, LockMode};
use crate::model::{
    Category, ClassificationKind, Note, NoteStatus, NoteVisibility, ObjectType, PriorEdge,
};
use crate::publish;
use crate::search::CategoryPrivacyFlags;
use crate::sort::{self, RenderItem};
use crate::storage::{layout, write_atomic, Book, NoteStore};
use crdt_sidecar::{load_stored_crdt_sidecar, warn_unreadable_crdt_sidecar, StoredCrdtSidecar};
use pulldown_cmark::Options;
use regex::Regex;

mod body_rewrite_guards;
mod book_stats;
mod category_listing;
mod category_maintenance;
pub(crate) mod crdt_sidecar;
mod embedding_details;
mod merge_commit;
mod merge_draft;
mod merge_privacy;
mod note_listings;
mod note_save;
mod pin_locked_save;
mod placement;
pub mod placement_suggestions;
mod render;
pub(crate) mod save_reconcile;
mod sidebar_summary;
mod split;
mod table_csv;

pub use book_stats::{book_stats, BookStats};
pub use category_listing::{category_listings, CategoryListing};
pub use category_maintenance::{
    cleanup_unused_default_categories, create_category, delete_category,
    unused_default_category_names,
};
use category_maintenance::{
    ensure_categories_declared, hydrate_categories_from_note_metadata,
    hydrate_categories_from_notes,
};
pub use embedding_details::{note_embedding_details, NoteEmbeddingDetails};
pub use merge_commit::{commit_merge, merge_notes, MergeCommitRequest, MergeNotesResult};
pub(crate) use merge_draft::distinct_source_ids;
pub use merge_draft::{prepare_merge, MergeDraft, MergeNotesRequest, SuccessorRepoint};
pub use merge_privacy::{
    strictest_privacy_for_merge, MergeInheritedProtection, MergePrivacyWarning, MergedPrivacy,
    MergedPrivacyFlags,
};
pub use note_listings::{
    book_order, list_note_titles, NoteTitleEntry, LIST_BODY_PREVIEW_MAX_CHARS,
};
use note_save::merge_inline_categories;
pub use note_save::{update_note, update_note_deferring_category_cleanup, NoteSaveOutcome};
pub use pin_locked_save::refuse_stale_pin_locked_editor_save;
pub use placement::{add_note_category, insert_note_after, NotePlacement};
pub use placement_suggestions::{
    placement_suggestions, CategorySuggestion, PlacementAnchor, PlacementSuggestions,
};
pub use render::render_note_markdown;
pub use sidebar_summary::{sidebar_summary, SidebarSummary};
pub use split::{split_note, SplitNoteOutcome, SplitNoteRequest};
use table_csv::{empty_table_grid, encode_csv};
pub use table_csv::{
    read_table_data, save_table_data, table_csv_revision_for_bytes, TableData,
    TableDataSaveOutcome, ABSENT_TABLE_CSV_REVISION,
};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct CreateNoteOptions {
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub vanishing: bool,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub vanish_days: Option<u32>,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub classification: Option<ClassificationKind>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct NoteNeighborSummary {
    pub id: String,
    pub title: String,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct NoteNeighbors {
    pub previous: Option<NoteNeighborSummary>,
    pub next: Option<NoteNeighborSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum NoteTokenCountMethod {
    EmbeddingTokenizer,
    SharedTokenizer,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct NoteTokenCount {
    pub count: usize,
    pub method: NoteTokenCountMethod,
    pub warning: bool,
}

pub fn note_matches_visibility(note: &Note, visibility: NoteVisibility) -> bool {
    if note.object_type == ObjectType::Commentary {
        return false;
    }
    match visibility {
        NoteVisibility::Active => note.metadata.is_visible_in_default_views(),
        NoteVisibility::Archived => {
            note.metadata.lifecycle.archived
                && !note.metadata.lifecycle.hidden
                && note.metadata.lifecycle.marked_for_deletion_at.is_none()
        }
        NoteVisibility::Trash => {
            !note.metadata.lifecycle.hidden
                && note.metadata.lifecycle.marked_for_deletion_at.is_some()
        }
        NoteVisibility::Hidden => {
            note.metadata.lifecycle.hidden
                && note.metadata.lifecycle.marked_for_deletion_at.is_none()
        }
    }
}

/// Render all sorted notes as the continuous book view. Notes hidden by a category
/// (`hide_tagged_notes`) are left out like note-level hidden ones; this also drops them from the
/// markdown/HTML exports built on it.
pub fn book_view(book: &Book) -> CoreResult<Vec<RenderItem>> {
    let (notes, categories, category_privacy) = book_view_inputs(book)?;
    Ok(render_book_view(book, notes, categories, &category_privacy))
}

/// Self-hidden categories (`hidden: true`, ancestors included) lose their heading; their notes
/// stay in place, since hiding a category never hides its notes.
fn render_book_view(
    book: &Book,
    notes: Vec<Note>,
    categories: Vec<Category>,
    category_privacy: &CategoryPrivacyFlags,
) -> Vec<RenderItem> {
    sort::render_hiding_categories(notes, categories, &book.config.book_render, &|name| {
        category_privacy.hides_category(name)
    })
}

/// The notes and categories [`book_view`] renders, with priors bridged over left-out notes.
fn book_view_inputs(book: &Book) -> CoreResult<(Vec<Note>, Vec<Category>, CategoryPrivacyFlags)> {
    let category_privacy = category_privacy_flags(book)?;
    let (mut notes, removed): (Vec<Note>, Vec<Note>) = book
        .store
        .read_all_notes()?
        .into_iter()
        .partition(|n| category_privacy.note_matches_visibility(n, NoteVisibility::Active));
    // Successors of a hidden/archived/trashed mid-chain note keep their place in the book.
    sort::bridge_priors_over_removed_notes(&mut notes, &removed);
    let categories = book.store.categories()?;
    Ok((notes, categories, category_privacy))
}

/// Export the book view as a single linear markdown manuscript.
pub fn export_markdown(book: &Book) -> CoreResult<String> {
    book_view_markdown(book, false)
}

/// The book view as markdown. With `show_object_images`, Picture and Drawing notes get an
/// `assets/...` image line: only for the HTML export, which inlines it. A saved `.md` file has no
/// assets folder beside it, and the in-app Book View does not resolve `assets/` paths.
fn book_view_markdown(book: &Book, show_object_images: bool) -> CoreResult<String> {
    let (mut notes, categories, category_privacy) = book_view_inputs(book)?;
    if show_object_images {
        crate::app::publish::show_object_assets_inline(&book.root, &mut notes)?;
    }
    let view = render_book_view(book, notes, categories, &category_privacy);
    Ok(sort::to_markdown(&view))
}

/// Export the book view as an HTML document, routing plugin-claimed code blocks through
/// `render_code_block`. Pass `&|_, _| None` for a plain export with no plugin rendering.
/// `assets/...` images are inlined as `data:` URIs so the single saved file shows them.
pub fn export_html(
    book: &Book,
    render_code_block: &dyn Fn(&str, &str) -> Option<String>,
) -> CoreResult<String> {
    let markdown = book_view_markdown(book, true)?;
    let cleaned = dialect::strip_comments(&markdown);
    let inline_asset_image =
        |image_source: &str| crate::app::publish::inline_asset_data_uri(&book.root, image_source);
    Ok(crate::publish::build_export_html(
        &book.metadata.name,
        &cleaned,
        render_code_block,
        &inline_asset_image,
    ))
}

/// The unsorted queue: quick captures awaiting organization. Excludes hidden (archived/private,
/// directly or by category) and marked-for-deletion notes; newest first.
pub fn unsorted_notes(book: &Book) -> CoreResult<Vec<NoteDto>> {
    let category_privacy = category_privacy_flags(book)?;
    let mut notes: Vec<Note> = book
        .store
        .read_all_notes()?
        .into_iter()
        .filter(|n| is_active_unsorted_note(n, &category_privacy))
        .collect();
    // ulid is time-ordered; descending gives newest-first.
    notes.sort_by(|a, b| b.id.ulid().cmp(a.id.ulid()));
    Ok(notes.iter().map(NoteDto::from_note).collect())
}

/// A note the Notebox lists: not yet placed in the book, and visible in default views.
fn is_active_unsorted_note(
    note: &Note,
    category_privacy: &crate::search::category_privacy::CategoryPrivacyFlags,
) -> bool {
    !note.is_sorted() && category_privacy.note_matches_visibility(note, NoteVisibility::Active)
}

/// All categories defined in the book.
pub fn all_categories(book: &Book) -> CoreResult<Vec<Category>> {
    hydrate_categories_from_note_metadata(book)?;
    declared_categories_by_name(book)
}

/// Declared categories, case-insensitively by name (the sidebar order).
fn declared_categories_by_name(book: &Book) -> CoreResult<Vec<Category>> {
    let mut categories = book.store.categories()?;
    categories.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(categories)
}

/// Every visible note (hidden / pending-deletion excluded), title-sorted. Backs views that
/// need the whole corpus at once — e.g. the graph view's nodes and edges.
pub fn list_notes(book: &Book) -> CoreResult<Vec<NoteDto>> {
    list_notes_with_visibility(book, NoteVisibility::Active)
}

pub fn list_notes_with_visibility(
    book: &Book,
    visibility: NoteVisibility,
) -> CoreResult<Vec<NoteDto>> {
    let category_privacy = category_privacy_flags(book)?;
    let mut notes: Vec<Note> = book
        .store
        .read_all_notes()?
        .into_iter()
        .filter(|n| category_privacy.note_matches_visibility(n, visibility))
        .collect();
    notes.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    Ok(notes
        .iter()
        .map(|note| NoteDto::with_hidden_by_categories(note, &category_privacy))
        .collect())
}

/// Note files that failed to load on the last scan (bad frontmatter, unparseable id or body,
/// etc). Call after `list_notes`/`unsorted_notes` (which populate this) to surface a warning —
/// the affected files are left untouched on disk, never deleted or moved.
pub fn note_load_issues(book: &Book) -> Vec<crate::storage::NoteLoadIssue> {
    book.store.load_issues()
}

pub fn note_neighbors(book: &Book, id: &str) -> CoreResult<NoteNeighbors> {
    let target = NoteId::parse(id)?;
    let items = book_view(book)?;
    let ordered_ids: Vec<NoteId> = items
        .into_iter()
        .filter_map(|item| match item {
            RenderItem::Note(note) => Some(note.id),
            RenderItem::Heading { .. } => None,
        })
        .collect();
    let Some(index) = ordered_ids
        .iter()
        .position(|candidate| candidate == &target)
    else {
        return Ok(NoteNeighbors {
            previous: None,
            next: None,
        });
    };
    let previous = match index.checked_sub(1) {
        Some(previous_index) => neighbor_summary(book, &ordered_ids[previous_index])?,
        None => None,
    };
    let next = match ordered_ids.get(index + 1) {
        Some(next_id) => neighbor_summary(book, next_id)?,
        None => None,
    };
    Ok(NoteNeighbors { previous, next })
}

/// A PIN-locked neighbour's stored summary is ciphertext, so it is blanked exactly as
/// [`NoteDto::from_note`] blanks it; the title is never encrypted.
fn neighbor_summary(book: &Book, id: &NoteId) -> CoreResult<Option<NoteNeighborSummary>> {
    let Some(note) = book.store.read_note_if_exists(id)? else {
        return Ok(None);
    };
    let summary = if note.is_pin_locked() {
        String::new()
    } else {
        note.summary
    };
    Ok(Some(NoteNeighborSummary {
        id: note.id.to_string(),
        title: note.title,
        summary,
    }))
}

/// Fetch a single note by id string.
pub fn get_note(book: &Book, id: &str) -> CoreResult<NoteDto> {
    let id = NoteId::parse(id)?;
    let note = book.store.read_note(&id)?;
    Ok(NoteDto::with_hidden_by_categories(
        &note,
        &category_privacy_flags(book)?,
    ))
}

/// Create a new unsorted note. If `inherit_from` is given, the new note copies that note's
/// categories (the "New Note inherits the selected note's categories" behavior, ui-views.md).
pub fn create_note(
    book: &Book,
    object_type: ObjectType,
    title: &str,
    inherit_from: Option<&str>,
) -> CoreResult<NoteDto> {
    create_note_with_options(
        book,
        object_type,
        title,
        inherit_from,
        CreateNoteOptions::default(),
    )
}

pub fn create_note_with_options(
    book: &Book,
    object_type: ObjectType,
    title: &str,
    inherit_from: Option<&str>,
    options: CreateNoteOptions,
) -> CoreResult<NoteDto> {
    let mut note = book.new_note(object_type, title)?;
    if object_type == ObjectType::Note {
        if let Some(classification) = options.classification {
            note.metadata.classification.kind = classification;
            note.body = starter_template_for_classification(classification).to_string();
            book.save_note(&note)?;
        }
    }
    if options.vanishing {
        let days = options
            .vanish_days
            .unwrap_or(book.config.cleanup.default_vanish_days);
        note.metadata.lifecycle.vanish_at = Some(Utc::now() + Duration::days(days as i64));
        book.save_note(&note)?;
    }
    if let Some(source_id) = inherit_from {
        let source = book.store.read_note(&NoteId::parse(source_id)?)?;
        if !source.categories.is_empty() {
            note.categories = source.categories.clone();
            book.save_note(&note)?;
        }
    }
    if object_type == ObjectType::Table {
        let csv_path = layout::table_companion_csv_path(&book.root, &note.id);
        write_atomic(&csv_path, encode_csv(&empty_table_grid()).as_bytes())?;
    }
    Ok(NoteDto::from_note(&note))
}

fn starter_template_for_classification(classification: ClassificationKind) -> &'static str {
    match classification {
        ClassificationKind::Todo => "- [ ] ",
        ClassificationKind::Qa => "question: \nanswer: \n",
        ClassificationKind::Quote => "> Quote text\n\nSource: \n",
        ClassificationKind::Reference => "Author. (Year). Title. Source. URL.\n",
        ClassificationKind::Code => "```text\n\n```\n",
        _ => "",
    }
}

/// Metadata-only workflow status update for Kanban interactions. This avoids sending a stale body
/// copy back through `update_note` when the board only needs to change status/date metadata.
pub fn set_note_workflow_status(
    book: &Book,
    id: &str,
    status: Option<NoteStatus>,
    today_date: &str,
) -> CoreResult<NoteDto> {
    let today = NaiveDate::parse_from_str(today_date, "%Y-%m-%d").map_err(|error| {
        CoreError::InvalidBook(format!("invalid workflow date '{today_date}': {error}"))
    })?;
    let note_id = NoteId::parse(id)?;
    let mut note = book.store.read_note(&note_id)?;
    note.metadata.status = status;
    if status == Some(NoteStatus::Active) && note.metadata.dates.started.is_none() {
        note.metadata.dates.started = Some(FlexDate {
            date: Some(today),
            ..Default::default()
        });
    }
    if status == Some(NoteStatus::Done) && note.metadata.dates.completed.is_none() {
        note.metadata.dates.completed = Some(FlexDate {
            date: Some(today),
            ..Default::default()
        });
    }
    note.metadata.dates.updated = Utc::now();
    book.save_note(&note)?;
    Ok(NoteDto::from_note(&note))
}

/// Set (or clear) a note's sort position.
pub fn set_prior(book: &Book, id: &str, prior: Option<PriorEdge>) -> CoreResult<NoteDto> {
    let id = NoteId::parse(id)?;
    let mut note = book.store.read_note(&id)?;
    note.prior = prior;
    note.metadata.dates.updated = Utc::now();
    book.save_note(&note)?;
    Ok(NoteDto::from_note(&note))
}

/// Fork a note into a new identity that records its lineage.
///
/// Refuses PIN-locked notes: forking copies the stored ciphertext verbatim under a fresh id, but
/// `pinlock::notecrypt`'s AAD binds each field's ciphertext to its *own* ulid, so the fork would be
/// permanently undecryptable (an AEAD authentication failure) the moment anyone tried to unlock it.
pub fn fork_note(book: &Book, id: &str) -> CoreResult<NoteDto> {
    let note_id = NoteId::parse(id)?;
    let existing = book.store.read_note(&note_id)?;
    if existing.is_pin_locked() {
        return Err(CoreError::PinLock(
            "cannot fork a PIN-locked note; unlock it first".to_string(),
        ));
    }
    let forked = book.fork_note(&note_id)?;
    Ok(NoteDto::from_note(&forked))
}

/// Permanently delete a note. (The "mark for deletion" delay and purge are Phase 6; the
/// `lifecycle.marked_for_deletion_at` field already exists to support it.)
pub fn delete_note(book: &Book, id: &str) -> CoreResult<()> {
    let note_id = NoteId::parse(id)?;
    // Refuse a duplicated id before the commentary goes: the store's own delete rescans and
    // refuses too, but by then the note's commentary would already be gone.
    book.store.refresh()?;
    book.store.indexed_note_file_path(&note_id)?;
    // Dismissals go first: a failure then leaves the note intact (only its dismissals touched),
    // never a deleted note reported as an error.
    crate::pinlock::sidecar_hygiene::purge_duplicate_dismissals(book, &note_id)?;
    crate::app::commentary::delete_parent_commentary_now(book, id)?;
    book.delete_note(&note_id)
}

/// `warning`: the note is longer than the full-note vector's token budget
/// (`embedding.max_document_tokens`), so that vector covers only its head and tail.
pub fn note_token_count_from_shared_tokenizer(
    text: &str,
    max_document_tokens: usize,
) -> NoteTokenCount {
    let count = crate::text::tokenize(text).len();
    NoteTokenCount {
        count,
        method: NoteTokenCountMethod::SharedTokenizer,
        warning: count > max_document_tokens,
    }
}

/// Validate and import an image into the book's tracked `assets/` directory, returning the
/// book-relative path for an inline Markdown image reference.
pub fn import_asset(book: &Book, source_path: &str) -> CoreResult<String> {
    Ok(crate::app::image_assets::import_tracked_asset(book, source_path)?.relative_path)
}

#[cfg(test)]
mod tests;
