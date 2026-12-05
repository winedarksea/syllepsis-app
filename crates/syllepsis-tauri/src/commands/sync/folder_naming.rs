//! Local folder and remote root naming for notebooks.

use super::*;

pub(super) fn operator_root_from_remote_root(remote_root: &str) -> String {
    format!("/{}", remote_root.trim_start_matches('/'))
}

pub(super) fn cloud_book_sync_root(book: &Book) -> String {
    format!("/Syllepsis/{}/", safe_folder_name(&book.metadata.name))
}

fn safe_folder_name(name: &str) -> String {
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
    let folder = safe_folder_name(name);
    if folder.is_empty() {
        "untitled-book".to_string()
    } else {
        folder
    }
}
