//! Creating a note. The whole note (categories, starting body, classification, vanish date) is
//! built in memory and written once, so a failure leaves no half-configured note behind and no
//! later write is needed to file it where the user asked.

use super::*;

/// How a new note starts out. Everything defaults to a blank, uncategorized note.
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
    /// Categories to file the note under. Each must already exist: the caller picked them from
    /// the book, so an unknown name means it was renamed or deleted meanwhile, and the create is
    /// refused instead of bringing it back as a bare category.
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub categories: Vec<String>,
    /// The note's first body (a linked annotation, a synthesis note). Replaces the
    /// classification's starter template. Its inline `#tags` join the categories, and are declared
    /// when new, exactly as on an editor save.
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub body: Option<String>,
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

/// [`create_note`] with [`CreateNoteOptions`]. Every refusal comes before the first write.
pub fn create_note_with_options(
    book: &Book,
    object_type: ObjectType,
    title: &str,
    inherit_from: Option<&str>,
    options: CreateNoteOptions,
) -> CoreResult<NoteDto> {
    create_note_saving_with(
        book,
        object_type,
        title,
        inherit_from,
        options,
        |book, note| book.save_note(note),
    )
}

/// [`create_note_with_options`] with the note write routed through `save_note`, so tests can fail
/// it.
pub(super) fn create_note_saving_with(
    book: &Book,
    object_type: ObjectType,
    title: &str,
    inherit_from: Option<&str>,
    options: CreateNoteOptions,
    save_note: impl FnOnce(&Book, &Note) -> CoreResult<()>,
) -> CoreResult<NoteDto> {
    refuse_undeclared_categories(book, &options.categories)?;
    let inherited_categories = match inherit_from {
        Some(source_id) => book.store.read_note(&NoteId::parse(source_id)?)?.categories,
        None => Vec::new(),
    };

    let mut note = book.unsaved_note(object_type, title);
    if object_type == ObjectType::Note {
        if let Some(classification) = options.classification {
            note.metadata.classification.kind = classification;
            note.body = starter_template_for_classification(classification).to_string();
        }
    }
    if let Some(body) = options.body {
        note.body = body;
    }
    if options.vanishing {
        let days = options
            .vanish_days
            .unwrap_or(book.config.cleanup.default_vanish_days);
        note.metadata.lifecycle.vanish_at = Some(Utc::now() + Duration::days(days as i64));
    }
    for category in inherited_categories.into_iter().chain(options.categories) {
        if !note.categories.contains(&category) {
            note.categories.push(category);
        }
    }
    merge_inline_categories(&mut note);
    // Read before anything is written: an error after the save would report a saved note as not
    // created, and a retry would make a second one. A category declared below starts without
    // privacy flags, so reading them first gives the same answer.
    let category_privacy = category_privacy_flags(book)?;
    ensure_categories_declared(book, &note.categories)?;

    // The grid goes first: a CSV without its note is removed below, while a Table note without
    // its CSV would stay in the book.
    let table_csv_path = (object_type == ObjectType::Table)
        .then(|| layout::table_companion_csv_path(&book.root, &note.id));
    if let Some(csv_path) = &table_csv_path {
        write_atomic(csv_path, encode_csv(&empty_table_grid()).as_bytes())?;
    }
    if let Err(save_error) = save_note(book, &note) {
        if let Some(csv_path) = &table_csv_path {
            // Best effort: the save error is the one to report.
            let _ = std::fs::remove_file(csv_path);
        }
        return Err(save_error);
    }
    Ok(NoteDto::with_hidden_by_categories(&note, &category_privacy))
}

/// Refuse a requested category that has no category file. The stored name is compared too: on a
/// case-insensitive disk `Analysis` would otherwise read `analysis.md` and file the note under a
/// name no category has.
fn refuse_undeclared_categories(book: &Book, categories: &[String]) -> CoreResult<()> {
    for name in categories {
        let is_declared = match book.store.read_category(name) {
            Ok(stored) => stored.name == *name,
            Err(CoreError::NotFound(_)) => false,
            Err(error) => return Err(error),
        };
        if !is_declared {
            return Err(CoreError::NotFound(format!(
                "there is no category #{name} in this book, so the note was not created"
            )));
        }
    }
    Ok(())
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
