// The continuous Book View and the markdown/HTML exports built from the same sorted notes.

use crate::app::search::category_privacy_flags;
use crate::error::CoreResult;
use crate::markdown::dialect;
use crate::model::{Category, Note, NoteVisibility};
use crate::search::CategoryPrivacyFlags;
use crate::sort::{self, RenderItem};
use crate::storage::{Book, NoteStore};

/// Render all sorted notes as the continuous book view. Notes hidden by a category
/// (`hide_tagged_notes`) are left out like note-level hidden ones; the markdown/HTML exports
/// leave them out too.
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
///
/// Unlike the on-screen Book View, exports keep self-hidden categories' headings: dropping one
/// would run its notes on under the previous chapter's heading, misattributing them, and the
/// published site keeps those headings too (user decision, 2026-12-10).
fn book_view_markdown(book: &Book, show_object_images: bool) -> CoreResult<String> {
    let (mut notes, categories, _category_privacy) = book_view_inputs(book)?;
    if show_object_images {
        crate::app::publish::show_object_assets_inline(&book.root, &mut notes)?;
    }
    let view =
        sort::render_hiding_categories(notes, categories, &book.config.book_render, &|_| false);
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
    let icon_href = crate::app::book_cover::displayable_book_cover(&book.metadata)
        .map(crate::publish::favicon::emoji_favicon_href);
    Ok(crate::publish::build_export_html(
        &book.metadata.name,
        &cleaned,
        render_code_block,
        &inline_asset_image,
        icon_href.as_deref(),
    ))
}
