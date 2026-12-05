//! Publishing & serving (platform-infra.md "Import / Export / Serving", privacy-security.md):
//! the read-only static-site export and the git exclusion that keeps **private** content out of a
//! GitHub publish.
//!
//! This module is the pure, book-agnostic core — markdown→HTML rendering of the book view
//! (`render`, with its safety filters in `render_safety`), the publish-withheld set
//! ([`withheld`]), and the managed-`.gitignore`-block string transform — so all are unit-testable
//! without touching the filesystem. The book-aware side (gathering visible notes, writing files) lives in
//! [`crate::app::publish`].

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

pub use render::{
    build_export_html, push_html_for_publish, push_html_with_plugins, render_site,
    render_site_with_plugins, LinkRewriteContext,
};
pub(crate) use render::{escape_html, STYLE};

/// Visible text that replaces a link (label, autolink, or bare URL) to a note that is not published.
pub const UNPUBLISHED_NOTE_LINK_PLACEHOLDER: &str = "[unpublished note]";

/// Start marker of the app-managed private-exclusion block in `.gitignore`. Everything between the
/// markers is owned by Syllepsis and rewritten on each publish; anything outside is left untouched.
pub const GITIGNORE_BLOCK_START: &str = "# >>> syllepsis private (managed) >>>";
/// End marker of the managed block.
pub const GITIGNORE_BLOCK_END: &str = "# <<< syllepsis private (managed) <<<";

/// Replace (or insert) the managed private-exclusion block in an existing `.gitignore`, listing
/// `private_paths` (book-relative). Idempotent: re-running with the same paths yields the same
/// file, and the user's own non-managed lines are preserved. An empty `private_paths` removes the
/// block entirely so nothing lingers once everything is un-private'd.
pub fn apply_managed_gitignore(existing: &str, private_paths: &[String]) -> String {
    let mut kept = strip_managed_block(existing);

    if private_paths.is_empty() {
        return ensure_trailing_newline(&kept);
    }

    if !kept.is_empty() && !kept.ends_with('\n') {
        kept.push('\n');
    }
    if !kept.is_empty() {
        kept.push('\n');
    }
    kept.push_str(GITIGNORE_BLOCK_START);
    kept.push('\n');
    for path in private_paths {
        kept.push_str(path);
        kept.push('\n');
    }
    kept.push_str(GITIGNORE_BLOCK_END);
    kept.push('\n');
    kept
}

/// Remove the managed block (and the blank line that precedes it) from a `.gitignore` body.
fn strip_managed_block(existing: &str) -> String {
    let Some(start) = existing.find(GITIGNORE_BLOCK_START) else {
        return existing.to_string();
    };
    let head = existing[..start].trim_end_matches([' ', '\t', '\n', '\r']);
    let tail = match existing[start..].find(GITIGNORE_BLOCK_END) {
        Some(end_rel) => {
            let after = start + end_rel + GITIGNORE_BLOCK_END.len();
            existing[after..].trim_start_matches(['\n', '\r'])
        }
        // Unterminated marker (hand-edited): drop everything from the start marker on.
        None => "",
    };
    if tail.is_empty() {
        head.to_string()
    } else {
        format!("{head}\n{tail}")
    }
}

fn ensure_trailing_newline(text: &str) -> String {
    if text.is_empty() || text.ends_with('\n') {
        text.to_string()
    } else {
        format!("{text}\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn managed_block_is_inserted_and_idempotent() {
        let base = "_derived/\n_sync/\n_crdt/\n";
        let paths = vec![
            "note-secret-01.md".to_string(),
            "_categories/private.md".to_string(),
        ];
        let once = apply_managed_gitignore(base, &paths);
        assert!(once.contains(GITIGNORE_BLOCK_START));
        assert!(once.contains("note-secret-01.md"));
        assert!(once.starts_with("_derived/")); // user lines preserved up front
                                                // Re-applying the same paths must not duplicate or drift.
        assert_eq!(apply_managed_gitignore(&once, &paths), once);
    }

    #[test]
    fn managed_block_updates_and_clears() {
        let base = "_derived/\n";
        let with = apply_managed_gitignore(base, &["a.md".into()]);
        let changed = apply_managed_gitignore(&with, &["b.md".into()]);
        assert!(changed.contains("b.md"));
        assert!(!changed.contains("a.md"));
        // Clearing removes the block but keeps the user's lines.
        let cleared = apply_managed_gitignore(&changed, &[]);
        assert!(!cleared.contains(GITIGNORE_BLOCK_START));
        assert_eq!(cleared, "_derived/\n");
    }
}
