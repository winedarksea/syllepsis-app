use super::*;

const BOOK_ID_A: &str = "a1b2c3d4-0000-0000-0000-000000000001";
const BOOK_ID_B: &str = "f9e8d7c6-0000-0000-0000-000000000002";

fn book_meta_bytes_with_frontmatter(frontmatter: &str) -> Vec<u8> {
    format!("---\n{frontmatter}---\n").into_bytes()
}

#[test]
fn cloud_sync_root_keeps_ascii_name_and_appends_book_id_suffix() {
    assert_eq!(
        cloud_sync_root_for_book_identity("Field Notes", BOOK_ID_A),
        "/Syllepsis/Field Notes-00000001/"
    );
}

#[test]
fn cloud_sync_root_distinguishes_accented_name_from_its_ascii_prefix() {
    let cafe = cloud_sync_root_for_book_identity("Café", BOOK_ID_A);
    let caf = cloud_sync_root_for_book_identity("Caf", BOOK_ID_A);
    assert_eq!(cafe, "/Syllepsis/Café-00000001/");
    assert_ne!(cafe, caf);
}

#[test]
fn cloud_sync_root_keeps_all_cjk_name() {
    assert_eq!(
        cloud_sync_root_for_book_identity("日本語ノート", BOOK_ID_A),
        "/Syllepsis/日本語ノート-00000001/"
    );
}

#[test]
fn cloud_sync_root_differs_for_two_books_with_the_same_name() {
    assert_ne!(
        cloud_sync_root_for_book_identity("Journal", BOOK_ID_A),
        cloud_sync_root_for_book_identity("Journal", BOOK_ID_B)
    );
}

/// Two ULIDs minted in the same millisecond: identical 10-character timestamp head, different
/// random tail (the shape `Book::create` produces for notebooks created close together).
#[test]
fn cloud_sync_root_differs_for_same_name_books_whose_ulids_share_a_timestamp() {
    let first_ulid = "01HZY3K7Q8ABCDEFGHJKMNPQRS";
    let second_ulid = "01HZY3K7Q8ZYXWVTSRQPNMKJHG";
    assert_eq!(first_ulid[..10], second_ulid[..10]);
    assert_ne!(
        cloud_sync_root_for_book_identity("Journal", first_ulid),
        cloud_sync_root_for_book_identity("Journal", second_ulid)
    );
}

#[test]
fn cloud_sync_root_replaces_path_hostile_characters_and_trims_dots_and_spaces() {
    assert_eq!(
        cloud_sync_root_for_book_identity(" ..a/b\\c:d*e?f\"g<h>i|j\u{7}k.. ", BOOK_ID_A),
        "/Syllepsis/a-b-c-d-e-f-g-h-i-j-k-00000001/"
    );
}

#[test]
fn cloud_sync_root_uses_placeholder_when_name_is_only_dots_and_spaces() {
    assert_eq!(
        cloud_sync_root_for_book_identity(" .. ", BOOK_ID_A),
        "/Syllepsis/untitled-book-00000001/"
    );
}

#[test]
fn remote_identity_check_allows_a_fresh_remote_without_book_file() {
    assert!(check_remote_book_identity(None, BOOK_ID_A).is_ok());
}

#[test]
fn remote_identity_check_allows_matching_book_id() {
    let bytes = book_meta_bytes_with_frontmatter(&format!("book_id: {BOOK_ID_A}\nname: Journal\n"));
    assert!(check_remote_book_identity(Some(&bytes), BOOK_ID_A).is_ok());
}

#[test]
fn remote_identity_check_refuses_mismatched_book_id_naming_both_ids() {
    let bytes = book_meta_bytes_with_frontmatter(&format!("book_id: {BOOK_ID_B}\nname: Journal\n"));
    let error = check_remote_book_identity(Some(&bytes), BOOK_ID_A).unwrap_err();
    assert!(error.contains(BOOK_ID_A), "{error}");
    assert!(error.contains(BOOK_ID_B), "{error}");
}

#[test]
fn remote_identity_check_refuses_book_file_without_book_id() {
    let bytes = book_meta_bytes_with_frontmatter("name: Journal\n");
    assert!(check_remote_book_identity(Some(&bytes), BOOK_ID_A).is_err());
}

#[test]
fn remote_identity_check_refuses_unparseable_book_file() {
    assert!(check_remote_book_identity(Some(b"no frontmatter here"), BOOK_ID_A).is_err());
    assert!(check_remote_book_identity(Some(&[0xff, 0xfe]), BOOK_ID_A).is_err());
}

/// A sync provider on OpenDAL's in-memory backend, so `verify_remote_book_identity` runs its real
/// `op.read` and `ErrorKind::NotFound` mapping rather than the pure byte check alone.
fn in_memory_sync_provider() -> OpenDalSyncProvider {
    OpenDalSyncProvider {
        provider: "memory".to_string(),
        op: in_memory_blocking_operator_for_tests(),
    }
}

#[test]
fn remote_identity_read_treats_a_missing_book_file_as_a_fresh_folder() {
    let remote = in_memory_sync_provider();
    assert!(verify_remote_book_identity(&remote, BOOK_ID_A).is_ok());
}

#[test]
fn remote_identity_read_allows_this_notebook_and_refuses_another() {
    let remote = in_memory_sync_provider();
    remote
        .op
        .write(
            HUMAN_READABLE_BOOK_META_SUFFIX,
            book_meta_bytes_with_frontmatter(&format!("book_id: {BOOK_ID_A}\nname: Journal\n")),
        )
        .unwrap();

    assert!(verify_remote_book_identity(&remote, BOOK_ID_A).is_ok());
    let error = verify_remote_book_identity(&remote, BOOK_ID_B).unwrap_err();
    assert!(error.contains("different notebook"), "{error}");
}
