//! The book's cover: one emoji icon stored as `cover` in `_book.md`, shown beside the title in the
//! Book View and used as the published site's favicon.
//!
//! `cover` was once documented as an image reference (object id or path), but nothing ever wrote
//! one. A stored value that fails [`is_displayable_book_cover`] (too long, a path, an image file
//! name, control characters) is kept on disk untouched and simply not shown: it is the user's
//! data, and dropping it silently would be worse than ignoring it.

use unicode_segmentation::UnicodeSegmentation;

use crate::error::{CoreError, CoreResult};
use crate::storage::book::read_book_meta;
use crate::storage::{Book, BookMetadata};

/// Upper bound on one cover grapheme. The one-grapheme rule is the real limit; this only stops a
/// pathological cluster (endless combining marks or ZWJ joins) from reaching the header or
/// favicon. Room for the longest real emoji: a family of four with skin tones is about 41 bytes,
/// a subdivision flag (England) 28.
pub const BOOK_COVER_MAX_BYTES: usize = 64;

/// Characters that mark a value as a path or file reference rather than an icon.
const PATH_OR_FILE_REFERENCE_CHARACTERS: [char; 3] = ['/', '\\', '.'];

/// Whether `cover` (already trimmed) is a short icon safe to show. Applied to user input before
/// saving and again on every read, since `_book.md` can be hand-edited or synced in.
pub fn is_displayable_book_cover(cover: &str) -> bool {
    cover.graphemes(true).count() == 1
        && cover.len() <= BOOK_COVER_MAX_BYTES
        && !cover.chars().any(char::is_control)
        && !cover.contains(PATH_OR_FILE_REFERENCE_CHARACTERS)
}

/// The book's cover if it is a displayable icon, else `None` (see the module docs).
pub fn displayable_book_cover(metadata: &BookMetadata) -> Option<&str> {
    metadata
        .cover
        .as_deref()
        .map(str::trim)
        .filter(|cover| is_displayable_book_cover(cover))
}

/// Trim `requested`; empty or whitespace-only clears the cover. Rejects anything that would not
/// display, so a save can never store a value the reader then hides.
pub fn normalize_book_cover(requested: Option<String>) -> CoreResult<Option<String>> {
    let Some(requested) = requested else {
        return Ok(None);
    };
    let trimmed = requested.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if !is_displayable_book_cover(trimmed) {
        return Err(CoreError::InvalidBook(format!(
            "the book cover must be a single emoji or character (at most \
             {BOOK_COVER_MAX_BYTES} bytes, no paths or file names)"
        )));
    }
    Ok(Some(trimmed.to_string()))
}

/// Set (or clear, with `None` or blank input) the book's cover and persist `_book.md`. The caller
/// holds the book mutex, which `&mut Book` already implies.
///
/// Re-reads `_book.md` first: metadata is otherwise only read at open, and a sync peer or another
/// editor may have changed other keys (author aliases, unknown keys, the body) since then. Saving
/// the stale in-memory copy would overwrite those edits.
pub fn set_book_cover(book: &mut Book, requested: Option<String>) -> CoreResult<Option<String>> {
    let cover = normalize_book_cover(requested)?;
    if let Some((mut on_disk, book_id_was_missing)) = read_book_meta(&book.root)? {
        if book_id_was_missing {
            // The parser minted a fresh id; keep the one this book was opened with.
            on_disk.book_id = book.metadata.book_id.clone();
        }
        book.metadata = on_disk;
    }
    book.metadata.cover = cover.clone();
    book.save_metadata()?;
    Ok(cover)
}

#[cfg(test)]
#[path = "book_cover_tests.rs"]
mod tests;
