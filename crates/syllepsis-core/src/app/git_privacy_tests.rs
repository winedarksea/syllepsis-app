//! Git exclusion regressions: the `.gitignore` rewrite never destroys the user's rules, the block
//! lists every file carrying withheld content (transitively), and files committed before they
//! became private leave the index.

use super::*;
use crate::app::commands::{create_note, update_note_with_prior};
use crate::app::git::test_support::{book_in_own_repository, git_stdout, tracked_files};
use crate::app::lifecycle::{set_category_exclude_from_publish, set_note_private};
use crate::model::{
    Category, CommentaryKind, CommentaryMetadata, CommentarySource, PriorEdge, PriorKind,
};

fn plain_book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("b"), "B").unwrap();
    (dir, book)
}

fn note_with(
    book: &Book,
    title: &str,
    body: &str,
    cats: &[&str],
    prior: Option<PriorEdge>,
) -> Note {
    let mut dto = create_note(book, ObjectType::Note, title, None).unwrap();
    dto.body = body.into();
    dto.categories = cats.iter().map(|c| c.to_string()).collect();
    dto.sorted = prior.is_some();
    dto.prior = prior;
    let id = update_note_with_prior(book, dto).unwrap().id;
    book.store
        .read_note(&crate::id::NoteId::parse(&id).unwrap())
        .unwrap()
}

fn write_category(book: &Book, name: &str, parent: Option<&str>) {
    let mut category = Category::new(name);
    category.parent = parent.map(str::to_string);
    book.store.write_category(&category).unwrap();
}

fn gitignore_bytes(book: &Book) -> Vec<u8> {
    std::fs::read(book.root.join(".gitignore")).unwrap()
}

#[test]
fn non_utf8_gitignore_is_refused_and_left_byte_identical() {
    let (_dir, book) = plain_book();
    let original: Vec<u8> = [b"my-rule/\n".as_slice(), &[0xff, 0xfe], b"\nkeep-me\n"].concat();
    std::fs::write(book.root.join(".gitignore"), &original).unwrap();
    let secret = note_with(&book, "Secret", "x", &[], None);
    set_note_private(&book, secret.id.as_str(), true).unwrap();

    let error = refresh_private_gitignore(&book).unwrap_err().to_string();
    assert!(error.contains("not valid UTF-8"), "got: {error}");
    assert!(error.contains(".gitignore"), "got: {error}");
    assert_eq!(gitignore_bytes(&book), original);
}

#[test]
fn unterminated_managed_block_refuses_and_names_the_file() {
    let (_dir, book) = plain_book();
    let original = format!(
        "_derived/\n{}\n/old.md\nusers-own-rule/\n",
        publish::GITIGNORE_BLOCK_START
    );
    std::fs::write(book.root.join(".gitignore"), &original).unwrap();

    let error = refresh_private_gitignore(&book).unwrap_err().to_string();
    assert!(error.contains(".gitignore"), "got: {error}");
    assert_eq!(gitignore_bytes(&book), original.as_bytes());
}

#[test]
fn missing_gitignore_is_created_with_the_block() {
    let (_dir, book) = plain_book();
    std::fs::remove_file(book.root.join(".gitignore")).unwrap();
    let secret = note_with(&book, "Secret", "x", &[], None);
    set_note_private(&book, secret.id.as_str(), true).unwrap();

    refresh_private_gitignore(&book).unwrap();
    let gitignore = String::from_utf8(gitignore_bytes(&book)).unwrap();
    assert!(gitignore.contains(&format!("/{}.md", secret.id.as_str())));
}

#[test]
fn block_lists_csv_commentary_and_withheld_only_assets_of_private_notes() {
    let (_dir, book) = plain_book();
    let assets = book.root.join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    std::fs::write(assets.join("private.png"), b"png").unwrap();
    std::fs::write(assets.join("shared.png"), b"png").unwrap();
    crate::sync::assign_asset_uuid(&book.root, "assets/private.png").unwrap();

    note_with(&book, "Public", "![s](assets/shared.png)", &[], None);
    let secret = note_with(
        &book,
        "Secret",
        "![p](assets/private.png) ![s](assets/shared.png)",
        &[],
        None,
    );
    std::fs::write(
        layout::table_companion_csv_path(&book.root, &secret.id),
        "a,b\n",
    )
    .unwrap();
    let child = book
        .new_commentary_note(
            "Proposal",
            CommentaryMetadata::new(
                secret.id.clone(),
                CommentaryKind::Comment,
                CommentarySource::User,
            ),
        )
        .unwrap();
    set_note_private(&book, secret.id.as_str(), true).unwrap();

    let excluded = refresh_private_gitignore(&book).unwrap().excluded_paths;
    for expected in [
        format!("{}.md", secret.id.as_str()),
        format!("{}.csv", secret.id.as_str()),
        format!("_commentary/{}.md", child.id.as_str()),
        "assets/private.png".to_string(),
        "assets/private.png.uuid".to_string(),
    ] {
        assert!(
            excluded.contains(&expected),
            "missing {expected}: {excluded:?}"
        );
    }
    assert!(
        !excluded.iter().any(|p| p.contains("shared.png")),
        "an asset a public note uses must stay committable: {excluded:?}"
    );
}

#[test]
fn block_is_transitive_over_subcategories_and_section_notes() {
    let (_dir, book) = plain_book();
    write_category(&book, "secret", None);
    write_category(&book, "secretsub", Some("secret"));
    let tagged = note_with(&book, "Tagged", "x", &["secretsub"], None);
    let opener = note_with(
        &book,
        "Opener",
        "y",
        &[],
        Some(PriorEdge::starts_category("secret")),
    );
    let in_section = note_with(
        &book,
        "Inside",
        "z",
        &[],
        Some(PriorEdge::follows(
            opener.id.clone(),
            PriorKind::NewParagraph,
        )),
    );
    let public = note_with(&book, "Public", "p", &[], None);
    set_category_exclude_from_publish(&book, "secret", true).unwrap();

    let excluded = refresh_private_gitignore(&book).unwrap().excluded_paths;
    for expected in [
        format!("{}.md", tagged.id.as_str()),
        format!("{}.md", opener.id.as_str()),
        format!("{}.md", in_section.id.as_str()),
        "_categories/secret.md".to_string(),
        "_categories/secretsub.md".to_string(),
    ] {
        assert!(
            excluded.contains(&expected),
            "missing {expected}: {excluded:?}"
        );
    }
    assert!(!excluded.contains(&format!("{}.md", public.id.as_str())));
}

#[test]
fn refresh_if_git_book_is_a_no_op_outside_git() {
    let (_dir, book) = plain_book();
    let before = gitignore_bytes(&book);
    let secret = note_with(&book, "Secret", "x", &[], None);
    set_note_private(&book, secret.id.as_str(), true).unwrap();
    assert!(refresh_private_gitignore_if_git_book(&book)
        .unwrap()
        .is_none());
    assert_eq!(gitignore_bytes(&book), before);
}

#[test]
fn note_committed_before_marked_private_leaves_the_index_but_stays_on_disk() {
    let Some((_dir, book)) = book_in_own_repository() else {
        return;
    };
    let note = note_with(&book, "Diary", "PRIVATE-SENTINEL", &[], None);
    let note_file = format!("{}.md", note.id.as_str());
    git_stdout(&book.root, &["add", "--", &note_file, ".gitignore"]);
    git_stdout(&book.root, &["commit", "-q", "-m", "first"]);
    assert!(tracked_files(&book.root).contains(&note_file));

    set_note_private(&book, note.id.as_str(), true).unwrap();
    let report = refresh_private_gitignore_if_git_book(&book)
        .unwrap()
        .expect("book is a git repository");

    assert_eq!(report.untracked_paths, vec![note_file.clone()]);
    assert!(!tracked_files(&book.root).contains(&note_file));
    let on_disk = std::fs::read_to_string(book.root.join(&note_file)).unwrap();
    assert!(
        on_disk.contains("PRIVATE-SENTINEL"),
        "the note file must survive untracking"
    );
    // Ignored now, so it does not come back as an untracked file either.
    let status = git_stdout(&book.root, &["status", "--porcelain", "--", &note_file]);
    assert!(
        status.starts_with("D "),
        "staged removal expected, got: {status}"
    );
    // Idempotent: nothing left to untrack.
    assert!(refresh_private_gitignore(&book)
        .unwrap()
        .untracked_paths
        .is_empty());
}

#[test]
fn pack_manifests_naming_a_withheld_note_are_withheld_with_their_conflict_copies() {
    use crate::app::pack_manifest::{BookPackManifest, NoteBaseline};
    let (_dir, book) = plain_book();
    let public = note_with(&book, "Public", "shared text", &[], None);
    let secret = note_with(&book, "Secret", "private text", &[], None);
    let baseline = NoteBaseline {
        pack_version: "1".into(),
        base_tracked_content_sha256: "hash".into(),
        crdt_backend: "lww".into(),
        base_crdt_snapshot_b64: "c25hcHNob3Q=".into(),
        unknown_fields: Default::default(),
    };
    let mut naming_secret = BookPackManifest::new("mixed-pack", "1");
    for note in [&public, &secret] {
        naming_secret
            .notes
            .insert(note.id.to_string(), baseline.clone());
    }
    naming_secret.save(&book.root).unwrap();
    std::fs::copy(
        book.root.join("_packs/mixed-pack.json"),
        book.root.join("_packs/mixed-pack.conflict-0123abcd.json"),
    )
    .unwrap();
    let mut public_only = BookPackManifest::new("public-pack", "1");
    public_only
        .notes
        .insert(public.id.to_string(), baseline.clone());
    public_only.save(&book.root).unwrap();
    std::fs::write(book.root.join("_packs/broken.json"), b"{ not json").unwrap();
    set_note_private(&book, secret.id.as_str(), true).unwrap();

    let excluded = refresh_private_gitignore(&book).unwrap().excluded_paths;

    for expected in [
        "_packs/mixed-pack.json",
        "_packs/mixed-pack.conflict-0123abcd.json",
        "_packs/broken.json",
    ] {
        assert!(
            excluded.contains(&expected.to_string()),
            "missing {expected}: {excluded:?}"
        );
    }
    assert!(
        !excluded.contains(&"_packs/public-pack.json".to_string()),
        "a manifest naming only public notes stays committable: {excluded:?}"
    );
}
