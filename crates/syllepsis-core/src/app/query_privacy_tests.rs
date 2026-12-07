//! Privacy gate for the REST/MCP query helpers: only notes the default search corpus would contain
//! may leave the app through these read paths.

use super::*;
use crate::app::lifecycle::{
    request_deletion, set_category_exclude_from_search, set_category_hidden,
    set_category_hide_tagged_notes, set_category_private, set_note_archived,
    set_note_exclude_from_search, set_note_hidden,
};
use crate::app::pinlock::{set_book_pin, set_note_pin_locked};
use crate::model::ObjectType;

const SHARED_CATEGORY: &str = "science";

/// One served note plus one note per gate, all Core priority and in the same category, so every
/// list helper would return all of them if the gate were missing.
struct GatedBook {
    _dir: tempfile::TempDir,
    book: Book,
    served_id: String,
    gated_ids_by_reason: Vec<(&'static str, String)>,
}

fn create_core_note_in_shared_category(book: &Book, title: &str) -> String {
    create_core_note_in_categories(book, title, &[SHARED_CATEGORY])
}

fn create_core_note_in_categories(book: &Book, title: &str, categories: &[&str]) -> String {
    let mut note = book.new_note(ObjectType::Note, title).unwrap();
    note.summary = format!("{title} summary");
    note.body = format!("{title} body");
    note.categories = categories.iter().map(|c| c.to_string()).collect();
    note.metadata.classification.priority = Priority::Core;
    book.save_note(&note).unwrap();
    note.id.as_str().to_string()
}

fn gated_book() -> GatedBook {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    let served_id = create_core_note_in_shared_category(&book, "served");

    let excluded = create_core_note_in_shared_category(&book, "excluded");
    set_note_exclude_from_search(&book, &excluded, true).unwrap();
    let hidden = create_core_note_in_shared_category(&book, "hidden");
    set_note_hidden(&book, &hidden, true).unwrap();
    let archived = create_core_note_in_shared_category(&book, "archived");
    set_note_archived(&book, &archived, true).unwrap();
    let trashed = create_core_note_in_shared_category(&book, "trashed");
    request_deletion(&book, &trashed).unwrap();
    let locked = create_core_note_in_shared_category(&book, "locked");
    let key = set_book_pin(&book, "123456", None).unwrap();
    set_note_pin_locked(&book, &locked, true, &key).unwrap();
    // Category-level flags: the notes' own lifecycle flags stay untouched.
    let private_category =
        create_core_note_in_categories(&book, "private category", &[SHARED_CATEGORY, "diary"]);
    set_category_private(&book, "diary", true).unwrap();
    let hidden_category =
        create_core_note_in_categories(&book, "hidden category", &[SHARED_CATEGORY, "vault"]);
    set_category_hide_tagged_notes(&book, "vault", true).unwrap();
    let excluded_category =
        create_core_note_in_categories(&book, "excluded category", &[SHARED_CATEGORY, "journal"]);
    set_category_exclude_from_search(&book, "journal", true).unwrap();

    GatedBook {
        _dir: dir,
        book,
        served_id,
        gated_ids_by_reason: vec![
            ("excluded", excluded),
            ("hidden", hidden),
            ("archived", archived),
            ("trashed", trashed),
            ("locked", locked),
            ("private-category", private_category),
            ("hidden-category", hidden_category),
            ("excluded-category", excluded_category),
        ],
    }
}

fn assert_only_served(fixture: &GatedBook, notes: &[NoteDto], helper: &str) {
    let ids: Vec<&str> = notes.iter().map(|note| note.id.as_str()).collect();
    for (reason, gated_id) in &fixture.gated_ids_by_reason {
        assert!(
            !ids.contains(&gated_id.as_str()),
            "{helper} leaked a {reason} note"
        );
    }
    assert_eq!(ids, vec![fixture.served_id.as_str()], "{helper}");
}

#[test]
fn recent_notes_serves_only_searchable_notes() {
    let fixture = gated_book();
    let notes = recent_notes(&fixture.book, 50).unwrap();
    assert_only_served(&fixture, &notes, "recent_notes");
}

#[test]
fn core_notes_serves_only_searchable_notes() {
    let fixture = gated_book();
    let notes = core_notes(&fixture.book).unwrap();
    assert_only_served(&fixture, &notes, "core_notes");
}

#[test]
fn notes_by_category_serves_only_searchable_notes() {
    let fixture = gated_book();
    let notes = notes_by_category(&fixture.book, SHARED_CATEGORY).unwrap();
    assert_only_served(&fixture, &notes, "notes_by_category");
}

#[test]
fn served_unsorted_notes_serves_only_searchable_notes() {
    // Every fixture note has no prior, so all of them sit in the unsorted queue.
    let fixture = gated_book();
    let notes = served_unsorted_notes(&fixture.book, 50).unwrap();
    assert_only_served(&fixture, &notes, "served_unsorted_notes");
}

#[test]
fn served_note_by_id_hides_gated_notes_like_missing_ones() {
    let fixture = gated_book();
    let served = served_note_by_id(&fixture.book, &fixture.served_id).unwrap();
    assert_eq!(served.unwrap().id, fixture.served_id);
    for (reason, gated_id) in &fixture.gated_ids_by_reason {
        assert!(
            served_note_by_id(&fixture.book, gated_id)
                .unwrap()
                .is_none(),
            "served_note_by_id returned a {reason} note"
        );
    }
    let missing_id = crate::id::NoteId::generate("note", "missing")
        .as_str()
        .to_string();
    assert!(served_note_by_id(&fixture.book, &missing_id)
        .unwrap()
        .is_none());
    assert!(served_note_by_id(&fixture.book, "not a ulid")
        .unwrap()
        .is_none());
}

// ── References inside a served note ───────────────────────────────────────────

fn gated_id<'a>(fixture: &'a GatedBook, reason: &str) -> &'a str {
    fixture
        .gated_ids_by_reason
        .iter()
        .find(|(gate, _)| *gate == reason)
        .map(|(_, id)| id.as_str())
        .unwrap()
}

fn relative_date(anchor: &str, days: i64) -> crate::model::FlexDate {
    crate::model::FlexDate {
        relative_to: Some(NoteId::parse(anchor).unwrap()),
        relative_days: Some(days),
        ..Default::default()
    }
}

/// A served note whose prior, fork origin and `due` anchor name gated notes, while `scheduled`
/// is anchored on the served note (a reference that must survive).
fn save_note_referencing_gated_notes(fixture: &GatedBook) -> String {
    use crate::model::{ForkInfo, PriorEdge, PriorKind};
    let book = &fixture.book;
    let mut note = book.new_note(ObjectType::Note, "referencing").unwrap();
    note.categories = vec![SHARED_CATEGORY.to_string()];
    note.prior = Some(PriorEdge::follows(
        NoteId::parse(gated_id(fixture, "hidden")).unwrap(),
        PriorKind::NewParagraph,
    ));
    note.metadata.fork = Some(ForkInfo {
        forked_from: NoteId::parse(gated_id(fixture, "locked")).unwrap(),
        forked_at: chrono::Utc::now(),
        extra: Default::default(),
    });
    note.metadata.dates.due = Some(relative_date(gated_id(fixture, "archived"), 3));
    note.metadata.dates.scheduled = Some(relative_date(&fixture.served_id, 1));
    book.save_note(&note).unwrap();
    note.id.as_str().to_string()
}

fn assert_gated_references_removed(fixture: &GatedBook, dto: &NoteDto) {
    assert!(dto.prior.is_none(), "prior named a hidden note");
    assert!(!dto.sorted, "sorted must mirror the dropped prior");
    assert!(dto.metadata.fork.is_none(), "fork named a locked note");
    let due = dto.metadata.dates.due.as_ref().unwrap();
    assert!(due.relative_to.is_none() && due.relative_days.is_none());
    let scheduled = dto.metadata.dates.scheduled.as_ref().unwrap();
    assert_eq!(
        scheduled.relative_to.as_ref().map(|id| id.as_str()),
        Some(fixture.served_id.as_str()),
        "an anchor on a served note must be kept"
    );
    let json = serde_json::to_string(dto).unwrap();
    for (reason, gated) in &fixture.gated_ids_by_reason {
        assert!(
            !json.contains(gated.as_str()),
            "payload named the {reason} note"
        );
    }
}

#[test]
fn served_note_by_id_drops_references_to_gated_notes() {
    let fixture = gated_book();
    let referencing_id = save_note_referencing_gated_notes(&fixture);
    let dto = served_note_by_id(&fixture.book, &referencing_id)
        .unwrap()
        .unwrap();
    assert_gated_references_removed(&fixture, &dto);
}

#[test]
fn list_helpers_drop_references_to_gated_notes() {
    let fixture = gated_book();
    let referencing_id = save_note_referencing_gated_notes(&fixture);
    for (helper, notes) in [
        ("recent_notes", recent_notes(&fixture.book, 50).unwrap()),
        (
            "notes_by_category",
            notes_by_category(&fixture.book, SHARED_CATEGORY).unwrap(),
        ),
    ] {
        let dto = notes
            .iter()
            .find(|note| note.id == referencing_id)
            .unwrap_or_else(|| panic!("{helper} lost the referencing note"));
        assert_gated_references_removed(&fixture, dto);
    }
}

#[test]
fn prior_naming_a_withheld_category_is_dropped_but_a_shared_one_is_kept() {
    use crate::model::PriorEdge;
    let fixture = gated_book();
    let book = &fixture.book;
    let mut starts_hidden_section = book.new_note(ObjectType::Note, "vault start").unwrap();
    starts_hidden_section.prior = Some(PriorEdge::starts_category("vault"));
    book.save_note(&starts_hidden_section).unwrap();
    let mut starts_shared_section = book.new_note(ObjectType::Note, "science start").unwrap();
    starts_shared_section.prior = Some(PriorEdge::starts_category(SHARED_CATEGORY));
    book.save_note(&starts_shared_section).unwrap();

    let hidden_section = served_note_by_id(book, starts_hidden_section.id.as_str())
        .unwrap()
        .unwrap();
    assert!(
        hidden_section.prior.is_none(),
        "prior named a hidden category"
    );
    assert!(!hidden_section.sorted);
    let shared_section = served_note_by_id(book, starts_shared_section.id.as_str())
        .unwrap()
        .unwrap();
    assert_eq!(
        shared_section.prior,
        Some(PriorEdge::starts_category(SHARED_CATEGORY))
    );
}

// ── Unreadable category files fail closed ─────────────────────────────────────

/// Overwrite a category's file with bytes that do not parse (a bad merge, conflict markers).
fn corrupt_category_file(book: &Book, name: &str) {
    let path = crate::storage::layout::categories_dir(&book.root)
        .join(crate::storage::layout::category_filename(name).unwrap());
    std::fs::write(path, "<<<<<<< ours\n---\nname: [unclosed\n---\n").unwrap();
}

#[test]
fn notes_of_a_corrupt_hidden_category_and_its_subcategory_are_withheld_by_every_api_helper() {
    use crate::model::{Category, PriorEdge};
    let fixture = gated_book();
    let book = &fixture.book;
    let mut subsection = Category::new("vault-annex");
    subsection.parent = Some("vault".to_string());
    book.store.write_category(&subsection).unwrap();
    let in_subsection =
        create_core_note_in_categories(book, "annex", &[SHARED_CATEGORY, "vault-annex"]);
    let mut starts_vault_section = book.new_note(ObjectType::Note, "vault start").unwrap();
    starts_vault_section.categories = vec![SHARED_CATEGORY.to_string()];
    starts_vault_section.prior = Some(PriorEdge::starts_category("vault"));
    book.save_note(&starts_vault_section).unwrap();
    corrupt_category_file(book, "vault");

    let withheld_ids = [
        gated_id(&fixture, "hidden-category"),
        in_subsection.as_str(),
    ];
    let listings = [
        ("recent_notes", recent_notes(book, 50).unwrap()),
        ("core_notes", core_notes(book).unwrap()),
        (
            "notes_by_category",
            notes_by_category(book, SHARED_CATEGORY).unwrap(),
        ),
        (
            "notes_by_category(vault)",
            notes_by_category(book, "vault").unwrap(),
        ),
    ];
    for (helper, notes) in &listings {
        for withheld in withheld_ids {
            assert!(
                notes.iter().all(|note| note.id.as_str() != withheld),
                "{helper} served a note of an unreadable hidden category"
            );
        }
    }
    for withheld in withheld_ids {
        assert!(served_note_by_id(book, withheld).unwrap().is_none());
    }
    let section_start = served_note_by_id(book, starts_vault_section.id.as_str())
        .unwrap()
        .unwrap();
    assert!(
        section_start.prior.is_none(),
        "prior named an unreadable category"
    );
    assert!(!section_start.sorted);
    // Unrelated notes are still served.
    assert!(served_note_by_id(book, &fixture.served_id)
        .unwrap()
        .is_some());
}

#[test]
fn category_only_hidden_note_is_served_without_naming_the_hidden_category() {
    let fixture = gated_book();
    let book = &fixture.book;
    let draft_id = create_core_note_in_categories(book, "draft", &[SHARED_CATEGORY, "drafts"]);
    set_category_hidden(book, "drafts", true).unwrap();

    let served = served_note_by_id(book, &draft_id).unwrap().unwrap();
    assert_eq!(served.categories, vec![SHARED_CATEGORY.to_string()]);
    let listed = notes_by_category(book, SHARED_CATEGORY).unwrap();
    let listed_draft = listed.iter().find(|note| note.id == draft_id).unwrap();
    assert!(!listed_draft.categories.contains(&"drafts".to_string()));
    assert!(
        notes_by_category(book, "drafts").unwrap().is_empty(),
        "a hidden category answers like an unknown one"
    );
}
