//! Flatten the [`SortTree`] into the continuous book view (core-concepts.md "The Book View").
//!
//! The structured [`RenderItem`] list is what the frontend renders (it carries the join kind,
//! list depth, and indent flags so the UI can lay each note out correctly). [`to_markdown`]
//! is a best-effort linear export for manuscript output; the structured items are the
//! authoritative form.
//!
//! Grouping rules applied here (from the prior-relationship table):
//! - `same_paragraph` notes flow into the preceding paragraph, space-separated.
//! - `bullet_point` / `numbered_list` notes become list items; a list item whose prior is
//!   itself a list item nests one level deeper (sub-list).
//! - `indented_new_paragraph` is a one-level indent, not recursive.

use serde::{Deserialize, Serialize};

use crate::id::NoteId;
use crate::model::{Category, Note, PriorKind};
use crate::sort::tree::{self, CategoryNode, NoteNode, SortTree};

/// Maximum markdown heading depth; deeper categories clamp to H6.
const MAX_HEADING_LEVEL: u8 = 6;

/// One element of the rendered book, in document order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RenderItem {
    /// A category rendered as a chapter/section heading.
    Heading {
        level: u8,
        text: String,
        category: String,
    },
    /// A note rendered in place with its join/list layout hints.
    Note(RenderedNote),
}

/// A note positioned in the book, with the layout hints the UI needs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderedNote {
    pub id: NoteId,
    pub summary: String,
    pub body: String,
    /// How this note joins its prior.
    pub join: PriorKind,
    /// List nesting depth: 0 = not a list item, 1 = top-level list, 2+ = nested.
    pub list_depth: u8,
    /// True for `indented_new_paragraph`.
    pub indented: bool,
    /// True when the list item is numbered rather than bulleted.
    pub numbered: bool,
    /// True when the note is PIN-locked (privacy-security.md "PIN-Locked Notes"); `summary`/`body`
    /// above are blanked rather than ciphertext whenever this is true — the continuous book view
    /// and markdown export have no session key to decrypt with, so (unlike the DTO read paths at
    /// the tauri boundary) there is no `present()`-equivalent bypass here yet.
    #[serde(default)]
    pub pin_locked: bool,
}

/// Convenience: build the tree and flatten it in one call.
pub fn render(notes: Vec<Note>, categories: Vec<Category>) -> Vec<RenderItem> {
    flatten(&tree::build(notes, categories))
}

/// Flatten a prebuilt tree into ordered render items (chapters, then unattached branches).
pub fn flatten(tree: &SortTree) -> Vec<RenderItem> {
    let mut items = Vec::new();
    for root in &tree.roots {
        flatten_category(root, &mut items);
    }
    // Branches (sorted-but-unplaced clusters) render after the main narrative, no heading.
    flatten_notes(&tree.branches, 0, &mut items);
    items
}

/// One chapter of a split publish: a root category (its heading text as the chapter title) with
/// every item that belongs to it — including nested subcategory headings/notes flattened inline,
/// since a subsection is part of its parent chapter's page, not a page of its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChapterRender {
    /// The root category's hashtag name (used to derive the chapter's filename/id).
    pub category: String,
    /// The root category's display heading text.
    pub heading_text: String,
    pub items: Vec<RenderItem>,
}

/// The book split into publishable chapters plus loose ("branch") notes, for multi-page publish
/// modes. `loose` mirrors what [`flatten`] appends after chapters with no heading of its own.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SplitRender {
    pub chapters: Vec<ChapterRender>,
    pub loose: Vec<RenderItem>,
}

/// Build the tree and split it into one [`ChapterRender`] per root category (subcategories flatten
/// into their parent chapter's item list, keeping their own heading levels) plus loose branch
/// notes. A root category with no notes anywhere in its subtree is skipped entirely — no empty
/// chapter page. Byte-for-byte, `flatten(&tree)` == concatenating every chapter's items with
/// `loose`, so [`render`]'s output does not change.
pub fn render_split(notes: Vec<Note>, categories: Vec<Category>) -> SplitRender {
    let tree = tree::build(notes, categories);
    let chapters = tree
        .roots
        .iter()
        .filter(|root| category_has_notes(root))
        .map(|root| {
            let mut items = Vec::new();
            flatten_category(root, &mut items);
            ChapterRender {
                category: root.category.name.clone(),
                heading_text: root.category.heading_text().to_string(),
                items,
            }
        })
        .collect();

    let mut loose = Vec::new();
    flatten_notes(&tree.branches, 0, &mut loose);

    SplitRender { chapters, loose }
}

/// True if a category subtree (itself or any descendant) has at least one note to publish.
fn category_has_notes(node: &CategoryNode) -> bool {
    !node.notes.is_empty() || node.children.iter().any(category_has_notes)
}

fn flatten_category(node: &CategoryNode, items: &mut Vec<RenderItem>) {
    let level = node.category.heading_level.clamp(1, MAX_HEADING_LEVEL);
    items.push(RenderItem::Heading {
        level,
        text: node.category.heading_text().to_string(),
        category: node.category.name.clone(),
    });
    flatten_notes(&node.notes, 0, items);
    for child in &node.children {
        flatten_category(child, items);
    }
}

/// Depth-first preorder over a note forest. `parent_list_depth` is the list depth of the
/// caller node when that node is itself a list item (0 otherwise), so a list item under a
/// list item nests one deeper.
fn flatten_notes(nodes: &[NoteNode], parent_list_depth: u8, items: &mut Vec<RenderItem>) {
    for node in nodes {
        let is_list = node.join.is_list_item();
        let list_depth = if is_list { parent_list_depth + 1 } else { 0 };
        let pin_locked = node.note.is_pin_locked();
        items.push(RenderItem::Note(RenderedNote {
            id: node.note.id.clone(),
            summary: if pin_locked {
                String::new()
            } else {
                node.note.summary.clone()
            },
            body: if pin_locked {
                String::new()
            } else {
                node.note.body.clone()
            },
            join: node.join,
            list_depth,
            indented: node.join == PriorKind::IndentedNewParagraph,
            numbered: node.join == PriorKind::NumberedList,
            pin_locked,
        }));
        // Children inherit this node's list depth only if this node is a list item.
        let child_parent_depth = if is_list { list_depth } else { 0 };
        flatten_notes(&node.children, child_parent_depth, items);
    }
}

/// Best-effort linear markdown for manuscript export.
pub fn to_markdown(items: &[RenderItem]) -> String {
    to_markdown_impl(items, false)
}

/// Identical to [`to_markdown`], but prepends `<span id="{note_id}"></span>` before each note's
/// content so a publish can deep-link to it (`#<note-id>`). Inline HTML passes through
/// pulldown-cmark untouched, including inside `same_paragraph` joins, so it survives rendering.
pub fn to_markdown_anchored(items: &[RenderItem]) -> String {
    to_markdown_impl(items, true)
}

fn to_markdown_impl(items: &[RenderItem], anchored: bool) -> String {
    let mut out = String::new();
    let mut paragraph = String::new();

    for item in items {
        match item {
            RenderItem::Heading { level, text, .. } => {
                flush_paragraph(&mut out, &mut paragraph);
                ensure_blank_separation(&mut out);
                out.push_str(&"#".repeat(*level as usize));
                out.push(' ');
                out.push_str(&escape_heading_text_for_markdown(text));
                out.push_str("\n\n");
            }
            RenderItem::Note(note) => {
                let content = note_content(note);
                if note.list_depth > 0 {
                    flush_paragraph(&mut out, &mut paragraph);
                    let indent = "  ".repeat((note.list_depth - 1) as usize);
                    let marker = if note.numbered { "1." } else { "-" };
                    // The anchor stays inline inside the list item — a block element would break
                    // the list — and the whole item is collapsed onto one line.
                    let item = single_line(&content);
                    let item = if anchored {
                        format!("{}{item}", note_anchor_inline(note))
                    } else {
                        item
                    };
                    out.push_str(&format!("{indent}{marker} {item}\n"));
                } else if note.join == PriorKind::SameParagraph && !paragraph.is_empty() {
                    paragraph.push(' ');
                    if anchored {
                        // Mid-paragraph, so the anchor must be inline HTML.
                        paragraph.push_str(&note_anchor_inline(note));
                    }
                    paragraph.push_str(content.trim());
                } else {
                    flush_paragraph(&mut out, &mut paragraph);
                    // Emit the anchor as its own block, not a leading inline span: a leading inline
                    // element suppresses CommonMark block recognition, so a note whose body starts
                    // with a heading, list, code fence, or blockquote would otherwise be swallowed
                    // into a plain paragraph and lose its formatting.
                    if anchored {
                        ensure_blank_separation(&mut out);
                        out.push_str(&note_anchor_block(note));
                        out.push_str("\n\n");
                    }
                    paragraph = content;
                }
            }
        }
    }
    flush_paragraph(&mut out, &mut paragraph);
    out.trim_end().to_string()
}

/// Inline anchor (a zero-width `<span>`) for a note joined into a surrounding paragraph or list
/// item, where a block-level element would break the enclosing block.
fn note_anchor_inline(note: &RenderedNote) -> String {
    format!("<span id=\"{}\"></span>", note.id.as_str())
}

/// Block-level anchor (an empty `<div>`) emitted on its own line before a note that starts a new
/// block. Unlike a leading inline `<span>`, a block element does not suppress CommonMark
/// recognition of a following block construct (heading, list, code fence, blockquote), so a note
/// whose body begins with such a construct still renders correctly while remaining deep-linkable.
fn note_anchor_block(note: &RenderedNote) -> String {
    format!("<div id=\"{}\"></div>", note.id.as_str())
}

/// Prefer the full body; fall back to the summary when the body is empty.
fn note_content(note: &RenderedNote) -> String {
    if note.body.trim().is_empty() {
        note.summary.clone()
    } else {
        note.body.clone()
    }
}

/// Category heading text is a plain-text name, not markdown: backslash-escape every character
/// that could start markup (raw HTML, links, emphasis, entities) and collapse it to one line, so
/// a name like `<script>…` or `[x](javascript:…)` renders literally instead of as markup.
fn escape_heading_text_for_markdown(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for ch in single_line(text).chars() {
        if matches!(
            ch,
            '\\' | '`'
                | '*'
                | '_'
                | '['
                | ']'
                | '<'
                | '>'
                | '&'
                | '!'
                | '#'
                | '|'
                | '~'
                | '('
                | ')'
                | '{'
                | '}'
        ) {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped
}

fn single_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn flush_paragraph(out: &mut String, paragraph: &mut String) {
    if paragraph.is_empty() {
        return;
    }
    ensure_blank_separation(out);
    out.push_str(paragraph.trim());
    out.push_str("\n\n");
    paragraph.clear();
}

/// Ensure the output ends with a blank line before starting a new block (unless empty).
fn ensure_blank_separation(out: &mut String) {
    if !out.is_empty() && !out.ends_with("\n\n") {
        if out.ends_with('\n') {
            out.push('\n');
        } else {
            out.push_str("\n\n");
        }
    }
}

#[cfg(test)]
#[path = "tests_heading_escape.rs"]
mod tests_heading_escape;

#[cfg(test)]
#[path = "tests_book_render.rs"]
mod tests;
