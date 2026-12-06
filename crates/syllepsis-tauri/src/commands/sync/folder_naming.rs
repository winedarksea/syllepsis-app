//! Local folder and remote root naming for notebooks, plus the remote identity check that keeps
//! one notebook from syncing into another notebook's remote folder.

use super::*;

/// How many trailing characters of the `book_id` go into the remote folder name. Trailing, not
/// leading: a ULID's head is its millisecond timestamp, so two notebooks created close together
/// share it, while the tail is random in both ULIDs and UUIDs. Eight characters keep the name
/// readable and make a same-name collision vanishingly unlikely.
const CLOUD_SYNC_FOLDER_BOOK_ID_SUFFIX_CHARS: usize = 8;

/// Folder name used when a notebook name is empty after sanitizing.
const UNTITLED_BOOK_FOLDER_NAME: &str = "untitled-book";

/// Characters that are invalid in a path segment on at least one supported filesystem or cloud
/// provider (Windows, OneDrive, Dropbox).
const PATH_HOSTILE_CHARACTERS: [char; 9] = ['/', '\\', ':', '*', '?', '"', '<', '>', '|'];

pub(super) fn operator_root_from_remote_root(remote_root: &str) -> String {
    format!("/{}", remote_root.trim_start_matches('/'))
}

/// The single source of a notebook's managed-cloud remote root.
pub(super) fn cloud_book_sync_root(book: &Book) -> String {
    cloud_sync_root_for_book_identity(&book.metadata.name, &book.metadata.book_id)
}

/// `/Syllepsis/{name}-{last 8 chars of book_id}/`. The name keeps Unicode so "Café" and "Caf",
/// or two all-CJK names, do not collapse onto one folder; the `book_id` suffix separates two
/// notebooks that share a name.
pub(super) fn cloud_sync_root_for_book_identity(book_name: &str, book_id: &str) -> String {
    let name_component = unicode_safe_path_segment(book_name);
    let name_component = if name_component.is_empty() {
        UNTITLED_BOOK_FOLDER_NAME.to_string()
    } else {
        name_component
    };
    let book_id_chars: Vec<char> = book_id.chars().collect();
    let suffix_start = book_id_chars
        .len()
        .saturating_sub(CLOUD_SYNC_FOLDER_BOOK_ID_SUFFIX_CHARS);
    let book_id_suffix: String = book_id_chars[suffix_start..].iter().collect();
    let book_id_component = unicode_safe_path_segment(&book_id_suffix);
    format!("/{HUMAN_READABLE_CLOUD_ROOT}{name_component}-{book_id_component}/")
}

/// Replaces path-hostile and control characters with `-` and trims leading/trailing dots and
/// whitespace (Windows and several providers reject or silently strip them).
fn unicode_safe_path_segment(raw: &str) -> String {
    raw.chars()
        .map(|ch| {
            if PATH_HOSTILE_CHARACTERS.contains(&ch) || ch.is_control() {
                '-'
            } else {
                ch
            }
        })
        .collect::<String>()
        .trim_matches(|ch: char| ch == '.' || ch.is_whitespace())
        .to_string()
}

/// Must run before the sync engine reads, writes, or deletes anything under the remote root.
/// Refuses a remote whose `_book.md` belongs to another notebook, so notes never leak between
/// notebooks that happen to map to the same folder.
pub(super) fn verify_remote_book_identity(
    remote: &OpenDalSyncProvider,
    local_book_id: &str,
) -> Result<(), String> {
    let remote_book_meta_bytes = match remote.op.read(HUMAN_READABLE_BOOK_META_SUFFIX) {
        Ok(buffer) => Some(buffer.to_vec()),
        Err(error) if error.kind() == opendal::ErrorKind::NotFound => None,
        Err(error) => {
            return Err(format!(
                "read remote {HUMAN_READABLE_BOOK_META_SUFFIX} to verify notebook identity: {error}"
            ))
        }
    };
    check_remote_book_identity(remote_book_meta_bytes.as_deref(), local_book_id)
}

/// Only the identity field: parsing the full `BookMetadata` would substitute a fresh random
/// `book_id` for a missing one and hide the problem behind a misleading mismatch.
#[derive(Deserialize)]
struct RemoteBookIdentity {
    book_id: Option<String>,
}

/// `None` means the remote has no `_book.md` yet (a fresh folder), which is safe to sync into.
/// An unreadable `_book.md` is refused: without an id we cannot prove the folder is ours.
pub(super) fn check_remote_book_identity(
    remote_book_meta_bytes: Option<&[u8]>,
    local_book_id: &str,
) -> Result<(), String> {
    let Some(bytes) = remote_book_meta_bytes else {
        return Ok(());
    };
    let text = std::str::from_utf8(bytes).map_err(|error| {
        format!("remote {HUMAN_READABLE_BOOK_META_SUFFIX} is not valid UTF-8: {error}; refusing to sync")
    })?;
    let (frontmatter, _) = split_frontmatter(text).ok_or_else(|| {
        format!("remote {HUMAN_READABLE_BOOK_META_SUFFIX} has no frontmatter; refusing to sync")
    })?;
    let identity: RemoteBookIdentity = serde_yaml::from_str(&frontmatter).map_err(|error| {
        format!("parse remote {HUMAN_READABLE_BOOK_META_SUFFIX}: {error}; refusing to sync")
    })?;
    let remote_book_id = identity.book_id.ok_or_else(|| {
        format!("remote {HUMAN_READABLE_BOOK_META_SUFFIX} has no book_id; refusing to sync")
    })?;
    if remote_book_id != local_book_id {
        return Err(format!(
            "remote folder belongs to a different notebook (remote book_id {remote_book_id}, \
             this notebook's book_id {local_book_id}); refusing to sync"
        ));
    }
    Ok(())
}

/// Local download folder name. ASCII-only by design (unchanged); collisions are resolved by
/// `unique_cloud_book_root`, which checks the local `book_id`.
fn ascii_only_folder_name(name: &str) -> String {
    name.chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

pub(super) fn safe_book_folder_name(name: &str) -> String {
    let folder = ascii_only_folder_name(name);
    if folder.is_empty() {
        UNTITLED_BOOK_FOLDER_NAME.to_string()
    } else {
        folder
    }
}
