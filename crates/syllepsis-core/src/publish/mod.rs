//! Publishing & serving (platform-infra.md "Import / Export / Serving", privacy-security.md):
//! the read-only static-site export and the git exclusion that keeps **private** content out of a
//! GitHub publish.
//!
//! This module is the pure, book-agnostic core — markdown→HTML rendering of the book view
//! (`render`, with its safety filters in `render_safety`), the publish-withheld set
//! ([`withheld`]), and the managed-`.gitignore`-block string transform — so all are unit-testable
//! without touching the filesystem. The book-aware side (gathering visible notes, writing files) lives in
//! [`crate::app::publish`].

pub mod favicon;
pub mod feed;
pub mod links;
mod render;
mod render_safety;
pub mod site;
pub mod withheld;

#[cfg(test)]
#[path = "tests_render_safety.rs"]
mod tests_render_safety;

#[cfg(test)]
#[path = "tests_render.rs"]
mod tests_render;

#[cfg(test)]
#[path = "tests_render_attrs_code.rs"]
mod tests_render_attrs_code;

pub use render::{
    build_export_html, push_html_for_publish, push_html_with_plugins, render_site,
    render_site_with_plugins, InlineImageSource, LinkRewriteContext,
};
pub(crate) use render::{escape_html, STYLE};

/// Visible text that replaces a link (label, autolink, or bare URL) to a note that is not published.
pub const UNPUBLISHED_NOTE_LINK_PLACEHOLDER: &str = "[unpublished note]";

mod gitignore_block;
pub use gitignore_block::{
    apply_managed_gitignore, UnterminatedManagedGitignoreBlock, GITIGNORE_BLOCK_END,
    GITIGNORE_BLOCK_START,
};
