//! Commit reviewed text-import preview items as notes.
//!
//! Validate-then-write: everything that can reject the request (category names, unreadable
//! existing category files, the after-note anchor id) is checked while building a [`CommitPlan`],
//! before the first write. A rejected commit therefore leaves the book untouched and is safe to
//! retry. Only I/O failures can interrupt the write phase; the report then lists exactly which
//! request items reached disk, so the UI can drop them from the preview instead of saving them a
//! second time on retry.

use std::collections::HashSet;

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::markdown::dialect;
use crate::model::{Category, Note, ObjectType, PriorEdge, PriorKind};
use crate::storage::{validate_single_path_component_name, Book, NoteStore};

use super::commit_origin::{PlannedOrigin, TextImportOriginRequest};
use super::{
    TextImportCategoryPreview, TextImportFrontmatter, TextImportPreviewItem,
    TextImportPriorPreviewTarget,
};

/// Heading level for categories the commit creates implicitly (placement, item tags, body
/// `#category` mentions) rather than from a detected source heading.
const IMPLICIT_CATEGORY_HEADING_LEVEL: u8 = 2;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum TextImportPlacement {
    Unsorted,
    Category { category: String },
    AfterNote { note_id: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct TextImportCommitRequest {
    pub items: Vec<TextImportPreviewItem>,
    pub categories: Vec<TextImportCategoryPreview>,
    pub placement: TextImportPlacement,
    /// Frontmatter to apply: dates and tags go to every committed note, status and aliases to the
    /// first committed note only.
    #[serde(default)]
    pub frontmatter: Option<TextImportFrontmatter>,
    /// Import batch and "Import as source" choices; absent means a new batch of own notes.
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub origin: Option<TextImportOriginRequest>,
    /// "Keep as reference": every note is saved with `lifecycle.reference_only`, outside the book
    /// and its placement queue. Needs [`TextImportPlacement::Unsorted`], since a placed note is by
    /// definition not reference-only. Independent of `origin`: source says who wrote the text,
    /// this says where it belongs. A retry of a partial commit must send it again.
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub keep_as_reference: bool,
}

/// Outcome of a commit that passed validation.
///
/// Contract: when `failure` is `None` every non-empty item was saved. When it is `Some`, the
/// write phase stopped at `failure.item_position`; exactly the items at `imported_item_positions`
/// are on disk and every later item is not. Items with a blank body are never saved and never
/// listed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct TextImportReport {
    /// Ids of the saved notes, in save order.
    pub imported: Vec<String>,
    /// Positions in `request.items` (array positions, not `TextImportPreviewItem::index`) of the
    /// saved items, parallel to `imported`.
    pub imported_item_positions: Vec<usize>,
    pub created_categories: Vec<String>,
    pub first_note_id: Option<String>,
    /// Set when an I/O error interrupted the write phase after validation passed.
    pub failure: Option<TextImportCommitFailure>,
    /// The batch every saved note was filed under; pass it back to retry the unsaved remainder
    /// as part of the same import.
    pub import_batch_id: String,
    /// The source every saved note points at, when imported as a source.
    pub source_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct TextImportCommitFailure {
    /// Position in `request.items` of the item whose save failed (it was not saved).
    pub item_position: usize,
    pub message: String,
}

/// One note ready to save, with the request position it came from.
struct PlannedNote {
    item_position: usize,
    note: Note,
}

/// Everything the commit will write, built without touching the disk.
struct CommitPlan {
    categories_to_create: Vec<Category>,
    notes: Vec<PlannedNote>,
    import_batch_id: String,
    source_id: Option<String>,
}

/// Validate the whole request, then write categories and notes.
///
/// Returns `Err` (with nothing written) for any validation failure, and `Err` (with no notes
/// written) if creating a category fails. Once notes start being written, an I/O failure yields
/// `Ok` with [`TextImportReport::failure`] set; see that type for the contract.
pub fn commit_text_import(
    book: &Book,
    request: TextImportCommitRequest,
) -> CoreResult<TextImportReport> {
    commit_with_note_saver(book, request, |note| book.save_note(note))
}

/// [`commit_text_import`] with the note saver injected, so tests can simulate an I/O failure
/// part-way through the write phase.
pub(super) fn commit_with_note_saver(
    book: &Book,
    request: TextImportCommitRequest,
    save_note: impl FnMut(&Note) -> CoreResult<()>,
) -> CoreResult<TextImportReport> {
    let plan = plan_text_import_commit(book, &request)?;
    for category in &plan.categories_to_create {
        book.store.write_category(category)?;
    }
    Ok(write_planned_notes(plan, save_note))
}

fn write_planned_notes(
    plan: CommitPlan,
    mut save_note: impl FnMut(&Note) -> CoreResult<()>,
) -> TextImportReport {
    let mut report = TextImportReport {
        imported: Vec::new(),
        imported_item_positions: Vec::new(),
        created_categories: plan
            .categories_to_create
            .into_iter()
            .map(|category| category.name)
            .collect(),
        first_note_id: None,
        failure: None,
        import_batch_id: plan.import_batch_id,
        source_id: plan.source_id,
    };
    for planned in plan.notes {
        if let Err(error) = save_note(&planned.note) {
            report.failure = Some(TextImportCommitFailure {
                item_position: planned.item_position,
                message: error.to_string(),
            });
            break;
        }
        report.imported.push(planned.note.id.to_string());
        report.imported_item_positions.push(planned.item_position);
    }
    report.first_note_id = report.imported.first().cloned();
    report
}

fn plan_text_import_commit(
    book: &Book,
    request: &TextImportCommitRequest,
) -> CoreResult<CommitPlan> {
    if request.items.is_empty() {
        return Err(CoreError::InvalidBook(
            "text import has no preview items to commit".to_string(),
        ));
    }
    if request.keep_as_reference && request.placement != TextImportPlacement::Unsorted {
        return Err(CoreError::InvalidBook(
            "imported notes cannot be both placed in the book and kept as reference; choose one"
                .to_string(),
        ));
    }
    let after_note_id = match &request.placement {
        TextImportPlacement::AfterNote { note_id } => Some(NoteId::parse(note_id)?),
        _ => None,
    };

    let planned_origin = PlannedOrigin::from_request(request.origin.as_ref())?;
    let mut category_plan = CategoryPlan::default();
    for category in &request.categories {
        category_plan.require(
            book,
            &category.name,
            &category.long_name,
            category.heading_level,
        )?;
    }
    if let TextImportPlacement::Category { category } = &request.placement {
        category_plan.require(book, category, category, IMPLICIT_CATEGORY_HEADING_LEVEL)?;
    }

    let mut notes = Vec::new();
    let mut previous_note_id: Option<NoteId> = None;
    let mut active_category = placement_start_category(&request.placement);
    for (item_position, item) in request.items.iter().enumerate() {
        if item.body.trim().is_empty() {
            continue;
        }
        if let Some(category) = &item.category_context {
            active_category = Some(category.clone());
        }

        let mut note = Note::new(
            ObjectType::Note,
            item.title.trim(),
            book.config.markdown.dialect_version.clone(),
        );
        note.body = item.body.clone();
        note.categories = categories_for_item(item);
        note.metadata.origin = planned_origin.origin_for_item(item);
        // Status and aliases describe the whole source file, so only the first committed note
        // carries them; the others are fragments of it. Tags and dates apply to every note.
        let is_first_committed_note = notes.is_empty();
        apply_frontmatter(
            &mut note,
            request.frontmatter.as_ref(),
            is_first_committed_note,
        );
        for category in &note.categories {
            category_plan
                .require(book, category, category, IMPLICIT_CATEGORY_HEADING_LEVEL)
                .map_err(|error| {
                    CoreError::InvalidBook(format!(
                        "text import item {item_position} (\"{}\"): {error}",
                        item.title.trim()
                    ))
                })?;
        }

        // A reference note gets no prior, not even one after the previous import: any prior counts
        // as a place in the book (`Note::is_sorted`).
        note.metadata.lifecycle.reference_only = request.keep_as_reference;
        note.prior = if request.keep_as_reference {
            None
        } else if let Some(previous) = previous_note_id.clone() {
            // An item explicitly marked as a category start (outline sections) begins its own
            // chain instead of following the previous imported note.
            if let Some(category) = intended_category_start(item) {
                Some(PriorEdge::starts_category(category))
            } else {
                Some(PriorEdge::follows(previous, intended_kind(item)))
            }
        } else if item_position == 0 {
            match &request.placement {
                TextImportPlacement::Unsorted => {
                    active_category.clone().map(PriorEdge::starts_category)
                }
                TextImportPlacement::Category { category } => {
                    Some(PriorEdge::starts_category(category.clone()))
                }
                TextImportPlacement::AfterNote { .. } => after_note_id
                    .clone()
                    .map(|id| PriorEdge::follows(id, intended_kind(item))),
            }
        } else {
            active_category.clone().map(PriorEdge::starts_category)
        };

        previous_note_id = Some(note.id.clone());
        notes.push(PlannedNote {
            item_position,
            note,
        });
    }

    Ok(CommitPlan {
        categories_to_create: category_plan.categories_to_create,
        notes,
        import_batch_id: planned_origin.import_batch_id().to_string(),
        source_id: planned_origin.source_id().map(str::to_string),
    })
}

/// Categories the commit needs, resolved against the book once each.
#[derive(Default)]
struct CategoryPlan {
    resolved_names: HashSet<String>,
    categories_to_create: Vec<Category>,
}

impl CategoryPlan {
    /// Record that `name` must exist after the commit. The first request for a name decides its
    /// long name and heading level, matching the order preview categories are listed in.
    ///
    /// Only a missing category file plans a new category. Any other read failure (unparseable
    /// file, permission error) aborts the commit: writing `Category::new` over it would silently
    /// drop the user's parent, icon and long name.
    fn require(
        &mut self,
        book: &Book,
        name: &str,
        long_name: &str,
        heading_level: u8,
    ) -> CoreResult<()> {
        if self.resolved_names.contains(name) {
            return Ok(());
        }
        validate_single_path_component_name(name, "category name")?;
        match book.store.read_category(name) {
            Ok(_) => {}
            Err(CoreError::NotFound(_)) => {
                let mut category = Category::new(name.to_string());
                category.long_name = if long_name.trim().is_empty() {
                    name.to_string()
                } else {
                    long_name.trim().to_string()
                };
                category.heading_level = heading_level.clamp(1, 6);
                self.categories_to_create.push(category);
            }
            Err(error) => {
                return Err(CoreError::InvalidBook(format!(
                    "category \"{name}\" exists but could not be read, so it was not overwritten: {error}"
                )));
            }
        }
        self.resolved_names.insert(name.to_string());
        Ok(())
    }
}

fn placement_start_category(placement: &TextImportPlacement) -> Option<String> {
    match placement {
        TextImportPlacement::Category { category } => Some(category.clone()),
        _ => None,
    }
}

fn intended_kind(item: &TextImportPreviewItem) -> PriorKind {
    item.intended_prior
        .as_ref()
        .map(|prior| prior.kind)
        .unwrap_or(PriorKind::NewParagraph)
}

/// The category this item explicitly starts, when its intended prior targets a category.
fn intended_category_start(item: &TextImportPreviewItem) -> Option<String> {
    let prior = item.intended_prior.as_ref()?;
    if prior.target != TextImportPriorPreviewTarget::Category {
        return None;
    }
    prior
        .target_label
        .clone()
        .or_else(|| item.category_context.clone())
}

/// Apply mapped Obsidian frontmatter to a note being committed. Falls back to `now` for missing
/// dates so `created`/`updated` stay populated exactly as before when no frontmatter is present.
/// `is_first_committed_note` gates status and aliases: copying a file-level "Also known as" into
/// every fragment of a split file would mislabel all of them.
fn apply_frontmatter(
    note: &mut Note,
    frontmatter: Option<&TextImportFrontmatter>,
    is_first_committed_note: bool,
) {
    let now = Utc::now();
    let Some(fm) = frontmatter else {
        note.metadata.dates.created = now;
        note.metadata.dates.updated = now;
        return;
    };
    note.metadata.dates.created = fm.created.unwrap_or(now);
    note.metadata.dates.updated = fm.updated.or(fm.created).unwrap_or(now);
    for tag in &fm.tags {
        if !tag.trim().is_empty() && !note.categories.contains(tag) {
            note.categories.push(tag.clone());
        }
    }
    if !is_first_committed_note {
        return;
    }
    if fm.status.is_some() {
        note.metadata.status = fm.status;
    }
    if !fm.aliases.is_empty() && note.summary.trim().is_empty() {
        note.summary = format!("Also known as: {}", fm.aliases.join(", "));
    }
}

fn categories_for_item(item: &TextImportPreviewItem) -> Vec<String> {
    let mut categories = Vec::new();
    if let Some(category) = &item.category_context {
        categories.push(category.clone());
    }
    for category in &item.categories {
        if !category.trim().is_empty() && !categories.contains(category) {
            categories.push(category.clone());
        }
    }
    for category in dialect::extract_categories(&item.body) {
        if !categories.contains(&category) {
            categories.push(category);
        }
    }
    categories
}
