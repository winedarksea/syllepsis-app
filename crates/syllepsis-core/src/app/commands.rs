//! The application command surface: framework-agnostic operations over a [`Book`].
//!
//! These are the functions the Tauri shell will expose as `#[tauri::command]` wrappers (and a
//! PWA worker can call directly). Keeping the logic here — not in the Tauri layer — means it
//! is unit-testable without a running app and shared across delivery targets (platform-infra.md
//! "share as much code as possible").

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::sync::LazyLock;

use crate::app::dto::NoteDto;
use crate::embeddings::repository::configured_model_fingerprint;
use crate::embeddings::{read_sidecar, StoredEmbedding};
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::markdown::dialect;
use crate::model::classification::Priority;
use crate::model::metadata::{FlexDate, LockMode, Metadata};
use crate::model::{
    Category, ClassificationKind, Note, NoteStatus, NoteVisibility, ObjectType, PriorEdge, PriorRef,
};
use crate::publish;
use crate::sort::{self, RenderItem};
use crate::storage::{layout, write_atomic, Book, NoteStore};
use pulldown_cmark::Options;
use regex::Regex;

/// Aggregate statistics about a book.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookStats {
    pub total_notes: usize,
    pub sorted_notes: usize,
    pub unsorted_notes: usize,
    pub hidden_notes: usize,
    pub archived_notes: usize,
    pub starred_notes: usize,
    pub notes_by_type: HashMap<String, usize>,
    pub notes_by_category: HashMap<String, usize>,
    pub total_categories: usize,
    pub notes_with_location: usize,
    pub avg_word_count: usize,
    pub notes_with_attachments: usize,
    pub ai_generated_notes: usize,
    pub uncategorized_notes: usize,
    pub created_this_week: usize,
    pub updated_this_week: usize,
    pub overdue_tasks: usize,
    pub core_priority_notes: usize,
    pub scheduled_for_deletion: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CreateNoteOptions {
    pub vanishing: bool,
    pub vanish_days: Option<u32>,
    pub classification: Option<ClassificationKind>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoteNeighborSummary {
    pub id: String,
    pub title: String,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoteNeighbors {
    pub previous: Option<NoteNeighborSummary>,
    pub next: Option<NoteNeighborSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteTokenCountMethod {
    EmbeddingTokenizer,
    SharedTokenizer,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteTokenCount {
    pub count: usize,
    pub method: NoteTokenCountMethod,
    pub warning: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoteEmbeddingDetails {
    pub status: String,
    pub generated_at_unix_ms: Option<i64>,
    pub model_id: Option<String>,
    pub dimensions: Option<usize>,
    pub summary_vector: Option<Vec<f32>>,
    pub full_note_vector: Option<Vec<f32>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeNotesRequest {
    pub target_note_id: String,
    pub source_note_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SplitNoteRequest {
    pub note_id: String,
    pub split_at: usize,
    pub second_title: Option<String>,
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

/// Render all sorted notes as the continuous book view.
pub fn book_view(book: &Book) -> CoreResult<Vec<RenderItem>> {
    let (mut notes, removed): (Vec<Note>, Vec<Note>) = book
        .store
        .read_all_notes()?
        .into_iter()
        .partition(|n| note_matches_visibility(n, NoteVisibility::Active));
    // Successors of a hidden/archived/trashed mid-chain note keep their place in the book.
    sort::bridge_priors_over_removed_notes(&mut notes, &removed);
    let categories = book.store.categories()?;
    Ok(sort::render(notes, categories))
}

/// Export the book view as a single linear markdown manuscript.
pub fn export_markdown(book: &Book) -> CoreResult<String> {
    Ok(sort::to_markdown(&book_view(book)?))
}

/// Export the book view as an HTML document, routing plugin-claimed code blocks through
/// `render_code_block`. Pass `&|_, _| None` for a plain export with no plugin rendering.
pub fn export_html(
    book: &Book,
    render_code_block: &dyn Fn(&str, &str) -> Option<String>,
) -> CoreResult<String> {
    let markdown = export_markdown(book)?;
    let cleaned = dialect::strip_comments(&markdown);
    Ok(crate::publish::build_export_html(
        &book.metadata.name,
        &cleaned,
        render_code_block,
    ))
}

pub fn render_note_markdown(
    book: &Book,
    note_id: Option<&str>,
    markdown: Option<&str>,
    render_code_block: &dyn Fn(&str, &str) -> Option<String>,
) -> CoreResult<String> {
    let body = match (note_id, markdown) {
        (_, Some(markdown)) => markdown.to_string(),
        (Some(note_id), None) => get_note(book, note_id)?.body,
        (None, None) => String::new(),
    };
    let cleaned = dialect::strip_comments(&body);
    let with_clozes = renderable_cloze_markup(&cleaned);
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    let mut html = String::new();
    publish::push_html_with_plugins(&mut html, &with_clozes, options, render_code_block);
    Ok(html)
}

static CLOZE_MARKUP_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\|\|(.+?)\|\|").unwrap());

fn renderable_cloze_markup(markdown: &str) -> String {
    CLOZE_MARKUP_RE
        .replace_all(markdown, |captures: &regex::Captures<'_>| {
            let cloze = parse_cloze_markup_inner(&captures[1]);
            let label = cloze
                .hint
                .filter(|hint| !hint.trim().is_empty())
                .unwrap_or_else(|| "show".to_string());
            format!(
                "<button type=\"button\" class=\"syl-cloze\" data-hidden=\"{}\">{}</button>",
                escape_html_attr(&cloze.hidden),
                escape_html_text(&label)
            )
        })
        .into_owned()
}

struct ClozeMarkup {
    hidden: String,
    hint: Option<String>,
}

fn parse_cloze_markup_inner(inner: &str) -> ClozeMarkup {
    let remainder = match inner.split_once("::") {
        Some((group, rest))
            if !group.is_empty()
                && group
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '_') =>
        {
            rest
        }
        _ => inner,
    };
    match remainder.split_once('|') {
        Some((hidden, hint)) => ClozeMarkup {
            hidden: hidden.to_string(),
            hint: Some(hint.to_string()),
        },
        None => ClozeMarkup {
            hidden: remainder.to_string(),
            hint: None,
        },
    }
}

fn escape_html_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn escape_html_attr(value: &str) -> String {
    escape_html_text(value).replace('"', "&quot;")
}

/// Aggregate statistics about a book.
pub fn book_stats(book: &Book) -> CoreResult<BookStats> {
    let all_notes = book.store.read_all_notes()?;
    let categories = all_categories(book)?;
    let now = Utc::now();
    let week_ago = now - Duration::days(7);

    let mut stats = BookStats {
        total_notes: 0,
        sorted_notes: 0,
        unsorted_notes: 0,
        hidden_notes: 0,
        archived_notes: 0,
        starred_notes: 0,
        notes_by_type: HashMap::new(),
        notes_by_category: HashMap::new(),
        total_categories: categories.len(),
        notes_with_location: 0,
        avg_word_count: 0,
        notes_with_attachments: 0,
        ai_generated_notes: 0,
        uncategorized_notes: 0,
        created_this_week: 0,
        updated_this_week: 0,
        overdue_tasks: 0,
        core_priority_notes: 0,
        scheduled_for_deletion: 0,
    };

    let mut total_words: usize = 0;

    for note in &all_notes {
        if note.object_type == ObjectType::Commentary {
            continue;
        }
        if note.metadata.lifecycle.marked_for_deletion_at.is_some() {
            stats.scheduled_for_deletion += 1;
            continue;
        }
        stats.total_notes += 1;
        if note.is_sorted() {
            stats.sorted_notes += 1;
        } else {
            stats.unsorted_notes += 1;
        }
        if note.metadata.lifecycle.hidden {
            stats.hidden_notes += 1;
        }
        if note.metadata.lifecycle.archived {
            stats.archived_notes += 1;
        }
        if note.metadata.classification.starred {
            stats.starred_notes += 1;
        }
        if note.location.is_some() {
            stats.notes_with_location += 1;
        }
        let type_key = note.object_type.id_prefix().to_string();
        *stats.notes_by_type.entry(type_key).or_insert(0) += 1;
        for cat in &note.categories {
            *stats.notes_by_category.entry(cat.clone()).or_insert(0) += 1;
        }

        total_words += note.body.split_whitespace().count();
        if note.asset.is_some() {
            stats.notes_with_attachments += 1;
        }
        if note.metadata.authorship.ai_generated {
            stats.ai_generated_notes += 1;
        }
        if note.categories.is_empty() {
            stats.uncategorized_notes += 1;
        }
        if note.metadata.dates.created >= week_ago {
            stats.created_this_week += 1;
        }
        if note.metadata.dates.updated >= week_ago {
            stats.updated_this_week += 1;
        }
        if note.metadata.classification.priority == Priority::Core {
            stats.core_priority_notes += 1;
        }
        if is_overdue(note, now) {
            stats.overdue_tasks += 1;
        }
    }

    stats.avg_word_count = if stats.total_notes > 0 {
        total_words / stats.total_notes
    } else {
        0
    };

    Ok(stats)
}

/// A note is an overdue task when it carries an absolute `due` date in the past and hasn't been
/// completed. Relative/anchor-based due dates are left undated here, matching the same
/// simplification `graph_analysis::resolve_note_ms` already makes.
fn is_overdue(note: &Note, now: DateTime<Utc>) -> bool {
    let Some(due_date) = note.metadata.dates.due.as_ref().and_then(|d| d.date) else {
        return false;
    };
    if note.metadata.status == Some(NoteStatus::Done) || note.metadata.dates.completed.is_some() {
        return false;
    }
    let Some(due_midnight) = due_date.and_hms_opt(0, 0, 0) else {
        return false;
    };
    let due_utc: DateTime<Utc> = chrono::TimeZone::from_utc_datetime(&Utc, &due_midnight);
    due_utc < now
}

/// The unsorted queue: quick captures awaiting organization. Excludes hidden (archived/private)
/// and marked-for-deletion notes; newest first.
pub fn unsorted_notes(book: &Book) -> CoreResult<Vec<NoteDto>> {
    let mut notes: Vec<Note> = book
        .store
        .read_all_notes()?
        .into_iter()
        .filter(|n| !n.is_sorted() && n.metadata.is_visible_in_default_views())
        .collect();
    // ulid is time-ordered; descending gives newest-first.
    notes.sort_by(|a, b| b.id.ulid().cmp(a.id.ulid()));
    Ok(notes.iter().map(NoteDto::from_note).collect())
}

/// All categories defined in the book.
pub fn all_categories(book: &Book) -> CoreResult<Vec<Category>> {
    hydrate_categories_from_note_metadata(book)?;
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
    let mut notes: Vec<Note> = book
        .store
        .read_all_notes()?
        .into_iter()
        .filter(|n| note_matches_visibility(n, visibility))
        .collect();
    notes.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    Ok(notes.iter().map(NoteDto::from_note).collect())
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
    let previous = index
        .checked_sub(1)
        .and_then(|previous_index| neighbor_summary(book, &ordered_ids[previous_index]).ok());
    let next = ordered_ids
        .get(index + 1)
        .and_then(|next_id| neighbor_summary(book, next_id).ok());
    Ok(NoteNeighbors { previous, next })
}

fn neighbor_summary(book: &Book, id: &NoteId) -> CoreResult<NoteNeighborSummary> {
    let note = book.store.read_note(id)?;
    Ok(NoteNeighborSummary {
        id: note.id.to_string(),
        title: note.title,
        summary: note.summary,
    })
}

/// Fetch a single note by id string.
pub fn get_note(book: &Book, id: &str) -> CoreResult<NoteDto> {
    let id = NoteId::parse(id)?;
    Ok(NoteDto::from_note(&book.store.read_note(&id)?))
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
        let empty: Vec<Vec<String>> = vec![vec![String::new(); 3]; 5];
        let csv_path = layout::table_companion_csv_path(&book.root, &note.id);
        write_atomic(&csv_path, encode_csv(&empty).as_bytes())?;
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

/// Persist edits to a note. Bumps the updated timestamp and folds any inline `#tags` in the
/// body into the category set (object-types.md: inline categories merge into the loose array).
///
/// Two policies are enforced here against the *stored* note: a locked note's body is protected
/// from direct edits (privacy-security.md — body changes must go through unlock or a proposed
/// rewrite), and editing a knowledge-pack note marks it `locally_modified` so a later pack-version
/// re-import will not overwrite the user's change (core-concepts.md).
///
/// When `dto.baseline_body` is present (the body the editor loaded), the save is folded through
/// the CRDT sidecar instead of a blind overwrite — see [`reconcile_crdt_on_save`] — so a stale
/// editor tab merges against concurrent changes rather than silently destroying them.
pub fn update_note(book: &Book, dto: NoteDto) -> CoreResult<NoteDto> {
    let baseline_body = dto.baseline_body.clone();
    let mut note = dto.into_note(book.config.markdown.dialect_version.clone())?;
    if matches!(note.object_type, ObjectType::Picture | ObjectType::Drawing)
        && note.metadata.lifecycle.archived
    {
        return Err(CoreError::InvalidBook(
            "pictures and drawings cannot be archived; delete them instead".to_string(),
        ));
    }
    // Refresh the cosmetic slug so the filename tracks the current title.
    note.id = note.id.with_regenerated_slug(&note.title);
    // `update_note` only edits notes that exist: creation goes through `create_note*`. A note
    // that vanished (deleted by sync) must not be silently recreated without its encryption
    // metadata, and an unparseable one (e.g. a git conflict in the frontmatter) must not be
    // overwritten by the next autosave, so both refuse instead of skipping every guard below.
    let stored = book.store.read_note_if_exists(&note.id)?.ok_or_else(|| {
        CoreError::NotFound(format!(
            "note {} no longer exists on disk; refusing to recreate it from an editor save",
            note.id.as_str()
        ))
    })?;
    // The DTO never carries unknown frontmatter keys; carry the stored ones over so a UI save
    // does not drop keys written by a newer build, a sync peer, or another editor.
    note.extra = stored.extra.clone();
    note.metadata.extra = stored.metadata.extra.clone();
    if stored.is_pin_locked() {
        // A locked note's summary/body can only change via the pin-lock re-encrypt path
        // (`pinlock::encrypt_for_save`), which stamps `dto.encryption` with a key_id matching
        // the note's before calling into this function. Any other caller — a plain
        // title/category edit while the session is locked, a stale/blanked DTO, a plugin write
        // — gets the stored ciphertext preserved untouched rather than clobbered with a
        // placeholder. This is the core-level safety net behind the tauri boundary's own
        // "session locked" rejection (privacy-security.md "PIN-Locked Notes").
        //
        // A genuine re-encrypt keeps a field's stored nonce only together with its stored
        // ciphertext (`encrypt_for_save` re-encrypts changed fields under a fresh nonce). A
        // blanked DTO (`NoteDto::from_note` of a locked note) carries the stored `encryption`
        // but empty fields; matching on `key_id` alone would save those empty strings under the
        // old nonces and make the note undecryptable.
        let is_genuine_reencrypt = note.encryption.as_ref().is_some_and(|meta| {
            stored.encryption.as_ref().is_some_and(|stored_meta| {
                stored_meta.key_id == meta.key_id
                    && (meta.summary_nonce != stored_meta.summary_nonce
                        || note.summary == stored.summary)
                    && (meta.body_nonce != stored_meta.body_nonce || note.body == stored.body)
            })
        });
        if is_genuine_reencrypt && note.body == stored.body {
            note.metadata.locked_asset_refs = stored.metadata.locked_asset_refs.clone();
        }
        if !is_genuine_reencrypt {
            note.summary = stored.summary.clone();
            note.body = stored.body.clone();
            note.encryption = stored.encryption.clone();
            // The refs describe the kept ciphertext's plaintext, so they travel with it.
            note.metadata.locked_asset_refs = stored.metadata.locked_asset_refs.clone();
        }
    } else if note.encryption.is_some() {
        return Err(CoreError::PinLock(
            "cannot lock a note via update_note; use app::pinlock::set_note_pin_locked".to_string(),
        ));
    }
    if stored.is_pin_locked()
        && stored.metadata.lifecycle.lock != LockMode::None
        && stored.body != note.body
    {
        // `encrypt_for_save` keeps the stored nonce+ciphertext when the plaintext is unchanged,
        // so differing ciphertext means a real body edit. The proposal path below cannot take
        // it: the proposal would hold ciphertext bound to a nonce that is then discarded, and
        // core has no key to store a plaintext proposal encrypted. Refuse instead.
        return Err(CoreError::Locked(format!(
            "'{}' is PIN-locked and has a lifecycle lock; remove one of the locks before \
             editing its body",
            stored.title
        )));
    }
    if stored.metadata.lifecycle.lock != LockMode::None && stored.body != note.body {
        crate::app::commentary::create_commentary(
            book,
            stored.id.as_str(),
            crate::model::CommentaryKind::Proposal,
            &note.body,
        )?;
        note.body = stored.body.clone();
    }
    // Remove categories that existed only because of a body #tag that has since been deleted.
    let old_body_cats = dialect::extract_categories(&stored.body);
    let new_body_cats = dialect::extract_categories(&note.body);
    let dropped: Vec<String> = old_body_cats
        .into_iter()
        .filter(|c| !new_body_cats.contains(c))
        .collect();
    note.categories.retain(|c| !dropped.contains(c));
    // Arm the flag the doc comment above already promises: a body edit to a pack member marks
    // it so a later re-import doesn't overwrite the change. Defense-in-depth alongside the
    // manifest-baseline hash check in `pack::note_import_status` — this flag travels with the
    // note's frontmatter (unlike the device-local `_packs/` manifest), so it survives sync to
    // a second device even before that device has its own manifest baseline.
    if !stored.metadata.packs.packs.is_empty() && stored.body != note.body {
        note.metadata.packs.locally_modified = true;
    }
    note.metadata.dates.updated = Utc::now();
    merge_inline_categories(&mut note);
    ensure_categories_declared(book, &note.categories)?;
    if stored.is_pin_locked() {
        // The editor's baseline is plaintext while the stored body is ciphertext, so a CRDT merge
        // would always look stale and merge ciphertext strings. Locked notes are whole-body LWW
        // (as in the sync engine); just keep that sidecar current with the new ciphertext.
        refresh_pin_locked_sidecar(book, &note)?;
    } else if let Some(baseline_body) = baseline_body {
        reconcile_crdt_on_save(book, &mut note, &stored, &baseline_body)?;
    }
    book.save_note(&note)?;
    cleanup_unused_default_categories(book)?;
    Ok(NoteDto::from_note(&note))
}

/// Fold an in-app save through the note's CRDT sidecar rather than a blind last-write-wins
/// overwrite, so Loro/LWW genuinely mediates concurrent *in-app* edits (not just sync passes).
///
/// `baseline_body` is the body the editor loaded. If `stored` still has that same body, this is
/// the ordinary case: the sidecar is simply kept current so the next sync pass has an accurate
/// record. If `stored`'s body has since diverged (another window saved, a plugin wrote through
/// `update_note`, or an external tool edited the file and a refresh picked it up), the body is
/// first resolved by [`three_way_merge_stale_save`], and only that result is recorded onto the
/// real sidecar as an ordinary local edit.
fn reconcile_crdt_on_save(
    book: &Book,
    note: &mut Note,
    stored: &Note,
    baseline_body: &str,
) -> CoreResult<()> {
    let backend = crate::crdt::select_crdt_backend(&book.config.sync);
    let actor = crate::sync::actor_id_for(&book.root)?;
    let sidecar_path = layout::crdt_sidecar_path(&book.root, &note.id);

    if stored.body != baseline_body {
        note.body =
            three_way_merge_stale_save(book, backend.as_ref(), stored, baseline_body, &note.body)?;
    }

    // Load the real sidecar (never a text-rebuilt stand-in) so this device's Loro peer continues
    // its own op counter: a rebuilt history reuses (peer, counter) ids that other replicas already
    // hold with different content, and their later merges silently drop or misplace ops.
    let mut live_doc =
        load_or_rebuild_sidecar(backend.as_ref(), &actor, &sidecar_path, &stored.body)?;
    live_doc.set_text(&note.body);
    write_atomic(&sidecar_path, &live_doc.snapshot()?)?;
    Ok(())
}

/// Merge the disk body and the editor body against the editor's `baseline_body` ancestor and
/// return the result. Loro folds both edits together; the LWW default can only pick one
/// whole-body winner, so the loser is preserved as a commentary `Proposal` rather than discarded.
///
/// The ancestor is rebuilt from text, so these replicas must never share a peer with a real
/// sidecar: every actor derives from a per-merge key, and none of these documents is persisted
/// or merged into the live sidecar. The `-disk`/`-editor` suffixes keep LWW's actor tie-break
/// (editor wins a same-millisecond tie).
fn three_way_merge_stale_save(
    book: &Book,
    backend: &dyn crate::crdt::CrdtBackend,
    stored: &Note,
    baseline_body: &str,
    editor_body: &str,
) -> CoreResult<String> {
    let merge_key = format!(
        "reconcile-{}-{}",
        stored.id.ulid(),
        sha256_hex_of_parts(&[baseline_body, &stored.body, editor_body])
    );
    let ancestor_actor = crate::crdt::ActorId::new(format!("{merge_key}-ancestor"));
    let ancestor_snapshot = backend
        .new_document(&ancestor_actor, baseline_body)
        .snapshot()?;

    let disk_actor = crate::crdt::ActorId::new(format!("{merge_key}-disk"));
    let mut disk_doc = backend.load_document(&disk_actor, &ancestor_snapshot)?;
    disk_doc.set_text(&stored.body);

    let editor_actor = crate::crdt::ActorId::new(format!("{merge_key}-editor"));
    let mut editor_doc = backend.load_document(&editor_actor, &ancestor_snapshot)?;
    editor_doc.set_text(editor_body);

    disk_doc.merge(&editor_doc.snapshot()?)?;
    let merged_body = disk_doc.text();

    if backend.name() == crate::crdt::LWW_BACKEND {
        // Whichever side merge didn't pick lost its edit outright. Preserve that loser as a
        // proposal so the user can review and reapply it (identical bodies have no loser).
        let loser_body = if merged_body == editor_body {
            (stored.body != merged_body).then_some(stored.body.as_str())
        } else {
            Some(editor_body)
        };
        if let Some(loser_body) = loser_body {
            crate::app::commentary::create_commentary(
                book,
                stored.id.as_str(),
                crate::model::CommentaryKind::Proposal,
                loser_body,
            )?;
        }
    }
    Ok(merged_body)
}

/// Keep a PIN-locked note's whole-body LWW sidecar in step with its new ciphertext. LWW is used
/// regardless of the book's backend, matching `pinlock::set_note_pin_locked` and the sync engine.
fn refresh_pin_locked_sidecar(book: &Book, note: &Note) -> CoreResult<()> {
    let actor = crate::sync::actor_id_for(&book.root)?;
    let sidecar_path = layout::crdt_sidecar_path(&book.root, &note.id);
    let mut doc =
        load_or_rebuild_sidecar(&crate::crdt::LwwBackend, &actor, &sidecar_path, &note.body)?;
    doc.set_text(&note.body);
    write_atomic(&sidecar_path, &doc.snapshot()?)
}

/// Hex SHA-256 over length-prefixed parts, so different splits of the same bytes never collide.
fn sha256_hex_of_parts(parts: &[&str]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update((part.len() as u64).to_le_bytes());
        hasher.update(part.as_bytes());
    }
    format!("{:x}", hasher.finalize())
}

/// Load the note's CRDT sidecar, or seed a fresh one from `fallback_text` if it's absent or
/// corrupt (markdown is always the source of truth — see the sync engine's identical fallback).
fn load_or_rebuild_sidecar(
    backend: &dyn crate::crdt::CrdtBackend,
    actor: &crate::crdt::ActorId,
    sidecar_path: &std::path::Path,
    fallback_text: &str,
) -> CoreResult<Box<dyn crate::crdt::NoteCrdt>> {
    if sidecar_path.exists() {
        Ok(backend
            .load_document(actor, &std::fs::read(sidecar_path)?)
            .unwrap_or_else(|_| backend.new_document(actor, fallback_text)))
    } else {
        Ok(backend.new_document(actor, fallback_text))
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

/// Declare a category file for any category referenced by a note that does not yet have one.
/// Without this, a `#tag` added to a note only lives in the note's frontmatter and never appears
/// in the sidebar (which lists declared categories). Existing category files are left untouched so
/// user customizations (icon, long name, privacy) survive.
fn ensure_categories_declared(book: &Book, categories: &[String]) -> CoreResult<()> {
    for name in categories {
        if name.trim().is_empty() {
            continue;
        }
        match book.store.read_category(name) {
            Ok(_) => {}
            Err(CoreError::NotFound(_)) => {
                book.store.write_category(&Category::new(name.clone()))?
            }
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn hydrate_categories_from_note_metadata(book: &Book) -> CoreResult<()> {
    let mut referenced_categories = BTreeSet::new();
    for note in book.store.read_all_notes()? {
        referenced_categories.extend(
            note.categories
                .into_iter()
                .filter(|category| !category.trim().is_empty()),
        );
        if let Some(PriorRef::Category(category)) = note.prior.map(|prior| prior.target) {
            if !category.trim().is_empty() {
                referenced_categories.insert(category);
            }
        }
    }
    let referenced_categories: Vec<String> = referenced_categories.into_iter().collect();
    ensure_categories_declared(book, &referenced_categories)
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
    crate::app::commentary::delete_parent_commentary_now(book, id)?;
    book.delete_note(&NoteId::parse(id)?)
}

pub fn note_token_count_from_shared_tokenizer(text: &str) -> NoteTokenCount {
    let count = crate::text::tokenize(text).len();
    NoteTokenCount {
        count,
        method: NoteTokenCountMethod::SharedTokenizer,
        warning: count > 2_000,
    }
}

pub fn note_embedding_details(book: &Book, id: &str) -> CoreResult<NoteEmbeddingDetails> {
    let note_id = NoteId::parse(id)?;
    let note = book.store.read_note(&note_id)?;
    let expected = configured_model_fingerprint(&book.config.embedding)?;
    let path = layout::embedding_sidecar_path(&book.root, &note.id);
    let sidecar = match read_sidecar(&path) {
        Ok(sidecar) => sidecar,
        Err(CoreError::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(NoteEmbeddingDetails {
                status: "missing".to_string(),
                generated_at_unix_ms: None,
                model_id: Some(expected.model_id),
                dimensions: Some(expected.dimensions),
                summary_vector: None,
                full_note_vector: None,
            });
        }
        Err(error) => {
            return Ok(NoteEmbeddingDetails {
                status: format!("unreadable: {error}"),
                generated_at_unix_ms: None,
                model_id: Some(expected.model_id),
                dimensions: Some(expected.dimensions),
                summary_vector: None,
                full_note_vector: None,
            });
        }
    };
    let status = if sidecar.note_ulid != note.id.ulid() || !sidecar.is_compatible_with(&expected) {
        "incompatible"
    } else if !sidecar.summary_is_fresh(&note) || !sidecar.full_note_is_fresh(&note) {
        "stale"
    } else {
        "fresh"
    };
    Ok(NoteEmbeddingDetails {
        status: status.to_string(),
        generated_at_unix_ms: Some(sidecar.generated_at_unix_ms),
        model_id: Some(sidecar.model.model_id),
        dimensions: Some(sidecar.model.dimensions),
        summary_vector: sidecar.summary.as_ref().map(stored_vector),
        full_note_vector: sidecar.full_note.as_ref().map(stored_vector),
    })
}

fn stored_vector(stored: &StoredEmbedding) -> Vec<f32> {
    stored.vector.0.clone()
}

/// Refuses PIN-locked notes on either side of the merge: `book.store.read_note` returns the raw
/// stored `Note`, which for a locked note means base64 ciphertext in `summary`/`body`. Merging that
/// as if it were plaintext would splice ciphertext together with unrelated text, corrupting it —
/// `B64.decode` (or the AEAD tag) then fails the next time anyone tries to unlock it.
pub fn merge_notes(book: &Book, request: MergeNotesRequest) -> CoreResult<NoteDto> {
    let target_id = NoteId::parse(&request.target_note_id)?;
    let mut target = book.store.read_note(&target_id)?;
    if target.is_pin_locked() {
        return Err(CoreError::PinLock(
            "cannot merge into a PIN-locked note; unlock it first".to_string(),
        ));
    }
    let mut merged_sections = vec![target.body.trim().to_string()]
        .into_iter()
        .filter(|section| !section.is_empty())
        .collect::<Vec<_>>();
    for source_id in &request.source_note_ids {
        if source_id == &request.target_note_id {
            continue;
        }
        let source = book.store.read_note(&NoteId::parse(source_id)?)?;
        if source.is_pin_locked() {
            return Err(CoreError::PinLock(
                "cannot merge a PIN-locked note; unlock it first".to_string(),
            ));
        }
        if !source.summary.trim().is_empty() && target.summary.trim().is_empty() {
            target.summary = source.summary.clone();
        }
        merge_string_set(&mut target.categories, &source.categories);
        if target.location.is_none() {
            target.location = source.location.clone();
        }
        if !source.body.trim().is_empty() {
            merged_sections.push(source.body.trim().to_string());
        }
    }
    target.body = merged_sections.join("\n\n---\n\n");
    target.metadata = merge_metadata_for_note_change(target.metadata);
    merge_inline_categories(&mut target);
    ensure_categories_declared(book, &target.categories)?;
    book.save_note(&target)?;
    Ok(NoteDto::from_note(&target))
}

fn merge_string_set(target: &mut Vec<String>, source: &[String]) {
    for item in source {
        if !target.contains(item) {
            target.push(item.clone());
        }
    }
}

fn merge_metadata_for_note_change(mut metadata: Metadata) -> Metadata {
    metadata.dates.updated = Utc::now();
    metadata
}

/// Refuses PIN-locked notes: like [`merge_notes`], the offset and body it operates on come from
/// `book.store.read_note`'s raw stored representation — base64 ciphertext for a locked note — so
/// splitting it would slice ciphertext at an arbitrary byte offset with no relation to the AEAD
/// tag or the encoded chunks, corrupting both halves.
pub fn split_note(book: &Book, request: SplitNoteRequest) -> CoreResult<(NoteDto, NoteDto)> {
    let note_id = NoteId::parse(&request.note_id)?;
    let mut first = book.store.read_note(&note_id)?;
    if first.is_pin_locked() {
        return Err(CoreError::PinLock(
            "cannot split a PIN-locked note; unlock it first".to_string(),
        ));
    }
    let split_at = request.split_at.min(first.body.len());
    if !first.body.is_char_boundary(split_at) {
        return Err(CoreError::InvalidBook(
            "split offset must be a UTF-8 character boundary".to_string(),
        ));
    }
    let second_body = first.body[split_at..].trim_start().to_string();
    first.body = first.body[..split_at].trim_end().to_string();
    first.metadata.dates.updated = Utc::now();
    book.save_note(&first)?;

    let mut second = book.new_note(
        first.object_type,
        request
            .second_title
            .filter(|title| !title.trim().is_empty())
            .unwrap_or_else(|| format!("{} (split)", first.title)),
    )?;
    second.summary = first.summary.clone();
    second.body = second_body;
    second.categories = first.categories.clone();
    second.location = first.location.clone();
    second.prior = Some(PriorEdge {
        target: crate::model::PriorRef::Note(first.id.clone()),
        kind: crate::model::PriorKind::NewParagraph,
    });
    second.metadata.classification = first.metadata.classification.clone();
    second.metadata.lifecycle = first.metadata.lifecycle.clone();
    second.metadata.packs = first.metadata.packs.clone();
    second.metadata.kanban = first.metadata.kanban.clone();
    book.save_note(&second)?;

    Ok((NoteDto::from_note(&first), NoteDto::from_note(&second)))
}

/// Create or overwrite a category.
///
/// Unknown category-file keys are backend-owned: an overwrite keeps the stored ones (the client
/// may have rebuilt the object without them) and a new category starts with none, so stray client
/// fields are never persisted.
pub fn create_category(book: &Book, mut category: Category) -> CoreResult<()> {
    category.extra = match book.store.read_category(&category.name) {
        Ok(stored) => stored.extra,
        Err(CoreError::NotFound(_)) => Default::default(),
        Err(error) => return Err(error),
    };
    book.store.write_category(&category)
}

/// Delete a category only when no notes or category hierarchy edges still depend on it.
pub fn delete_category(book: &Book, name: &str) -> CoreResult<()> {
    book.store.read_category(name)?;
    let usage = category_usage(book, name)?;
    if usage.has_any_reference() {
        return Err(CoreError::InvalidBook(format!(
            "category '{name}' is still used by notes or category structure"
        )));
    }
    book.store.delete_category(name)
}

fn cleanup_unused_default_categories(book: &Book) -> CoreResult<()> {
    for category in book.store.categories()? {
        if is_auto_deletable_category(book, &category)? {
            book.store.delete_category(&category.name)?;
        }
    }
    Ok(())
}

fn is_auto_deletable_category(book: &Book, category: &Category) -> CoreResult<bool> {
    Ok(!category_has_user_meaningful_fields(category)
        && !category_usage(book, &category.name)?.has_any_reference())
}

fn category_has_user_meaningful_fields(category: &Category) -> bool {
    let display_name = category.long_name.trim();
    (!display_name.is_empty() && display_name != category.name)
        || category.icon.is_some()
        || category.location.is_some()
        || category.region.is_some()
        || category.parent.is_some()
        || category.hidden
        || category.exclude_from_search
        || category.exclude_from_publish
}

struct CategoryUsage {
    note_categories: usize,
    prior_targets: usize,
    child_categories: usize,
}

impl CategoryUsage {
    fn has_any_reference(&self) -> bool {
        self.note_categories > 0 || self.prior_targets > 0 || self.child_categories > 0
    }
}

fn category_usage(book: &Book, name: &str) -> CoreResult<CategoryUsage> {
    let mut usage = CategoryUsage {
        note_categories: 0,
        prior_targets: 0,
        child_categories: 0,
    };

    for note in book.store.read_all_notes()? {
        if note.categories.iter().any(|category| category == name) {
            usage.note_categories += 1;
        }
        if matches!(note.prior.as_ref().map(|prior| &prior.target), Some(PriorRef::Category(category)) if category == name)
        {
            usage.prior_targets += 1;
        }
    }

    for category in book.store.categories()? {
        if category.parent.as_deref() == Some(name) {
            usage.child_categories += 1;
        }
    }

    Ok(usage)
}

/// Validate and import an image into the book's tracked `assets/` directory, returning the
/// book-relative path for an inline Markdown image reference.
pub fn import_asset(book: &Book, source_path: &str) -> CoreResult<String> {
    Ok(crate::app::image_assets::import_tracked_asset(book, source_path)?.relative_path)
}

/// Read the CSV companion file for a Table note. Returns an empty 5×3 grid if absent.
pub fn read_table_data(book: &Book, id: &str) -> CoreResult<Vec<Vec<String>>> {
    let id = NoteId::parse(id)?;
    let path = layout::table_companion_csv_path(&book.root, &id);
    if !path.exists() {
        return Ok(vec![vec![String::new(); 3]; 5]);
    }
    let text = std::fs::read_to_string(&path)?;
    Ok(decode_csv(&text))
}

/// Write the CSV companion file for a Table note.
pub fn save_table_data(book: &Book, id: &str, rows: Vec<Vec<String>>) -> CoreResult<()> {
    let id = NoteId::parse(id)?;
    let path = layout::table_companion_csv_path(&book.root, &id);
    write_atomic(&path, encode_csv(&rows).as_bytes())?;
    Ok(())
}

/// Encode a 2-D string grid as RFC-4180 CSV.
fn encode_csv(rows: &[Vec<String>]) -> String {
    rows.iter()
        .map(|row| {
            row.iter()
                .map(|cell| {
                    if cell.contains(',') || cell.contains('"') || cell.contains('\n') {
                        format!("\"{}\"", cell.replace('"', "\"\""))
                    } else {
                        cell.clone()
                    }
                })
                .collect::<Vec<_>>()
                .join(",")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Decode RFC-4180 CSV into a 2-D string grid.
fn decode_csv(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut chars = text.chars().peekable();
    let mut in_quotes = false;

    while let Some(ch) = chars.next() {
        match ch {
            '"' if in_quotes => {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cell.push('"');
                } else {
                    in_quotes = false;
                }
            }
            '"' => in_quotes = true,
            ',' if !in_quotes => {
                row.push(cell.clone());
                cell.clear();
            }
            '\n' if !in_quotes => {
                row.push(cell.clone());
                cell.clear();
                rows.push(row.clone());
                row.clear();
            }
            '\r' => {}
            c => cell.push(c),
        }
    }
    row.push(cell);
    if !row.iter().all(|c| c.is_empty()) || !rows.is_empty() {
        rows.push(row);
    }
    rows
}

/// Fold inline `#tags` from the body into the note's category array (deduplicated).
fn merge_inline_categories(note: &mut Note) {
    for tag in dialect::extract_categories(&note.body) {
        if !note.categories.contains(&tag) {
            note.categories.push(tag);
        }
    }
}

#[cfg(test)]
mod tests;
