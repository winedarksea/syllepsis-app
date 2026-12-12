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

use crate::config::BookRenderConfig;
use crate::id::NoteId;
use crate::model::{Category, Note, PriorKind};
use crate::sort::tree::{self, CategoryNode, NoteNode, SortTree};

/// Maximum markdown heading depth; deeper categories clamp to H6.
const MAX_HEADING_LEVEL: u8 = 6;
/// `RenderItem::Heading::depth` of a root category (a chapter).
const TOP_LEVEL_HEADING_DEPTH: u16 = 0;

/// Markdown list markers; nested and continuation lines indent past `marker + space`.
const BULLET_MARKER: &str = "-";
const NUMBERED_MARKER: &str = "1.";

/// One element of the rendered book, in document order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum RenderItem {
    /// A category rendered as a chapter/section heading.
    Heading {
        level: u8,
        /// Tree depth among shown headings: 0 for a top-level chapter, +1 per shown ancestor
        /// heading. A hidden ancestor adds nothing (same rule as `BookPosition::chapter_path`),
        /// so this indents a table of contents; `level` is the configured markdown level.
        depth: u16,
        text: String,
        category: String,
    },
    /// A note rendered in place with its join/list layout hints.
    Note(RenderedNote),
}

/// A note positioned in the book, with the layout hints the UI needs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct RenderedNote {
    pub id: NoteId,
    /// Never encrypted, so kept for PIN-locked notes too. Lets Book View seed Prev/Next's order.
    pub title: String,
    pub summary: String,
    pub body: String,
    /// How this note joins its prior.
    pub join: PriorKind,
    /// List nesting depth: 0 = not a list item, 1 = top-level list, 2+ = nested.
    pub list_depth: u16,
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
pub fn render(
    notes: Vec<Note>,
    categories: Vec<Category>,
    limits: &BookRenderConfig,
) -> Vec<RenderItem> {
    flatten(&tree::build(notes, categories), limits)
}

/// Like [`render`], but a category for which `hides_category` is true (a self-hidden category,
/// `hidden: true`) contributes no heading. Its notes still render in place: hiding a category
/// never hides its notes.
pub fn render_hiding_categories(
    notes: Vec<Note>,
    categories: Vec<Category>,
    limits: &BookRenderConfig,
    hides_category: &dyn Fn(&str) -> bool,
) -> Vec<RenderItem> {
    flatten_hiding_categories(&tree::build(notes, categories), limits, hides_category)
}

/// Flatten a prebuilt tree into ordered render items (chapters, then unattached branches).
pub fn flatten(tree: &SortTree, limits: &BookRenderConfig) -> Vec<RenderItem> {
    flatten_hiding_categories(tree, limits, &|_| false)
}

fn flatten_hiding_categories(
    tree: &SortTree,
    limits: &BookRenderConfig,
    hides_category: &dyn Fn(&str) -> bool,
) -> Vec<RenderItem> {
    let max_list_depth = max_list_depth(limits);
    let mut items = Vec::new();
    for root in &tree.roots {
        flatten_category(
            root,
            TOP_LEVEL_HEADING_DEPTH,
            max_list_depth,
            hides_category,
            &mut items,
        );
    }
    // Branches (sorted-but-unplaced clusters) render after the main narrative, no heading.
    flatten_notes(&tree.branches, max_list_depth, &mut items);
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
pub fn render_split(
    notes: Vec<Note>,
    categories: Vec<Category>,
    limits: &BookRenderConfig,
) -> SplitRender {
    let max_list_depth = max_list_depth(limits);
    let tree = tree::build(notes, categories);
    let chapters = tree
        .roots
        .iter()
        .filter(|root| category_has_notes(root))
        .map(|root| {
            let mut items = Vec::new();
            flatten_category(
                root,
                TOP_LEVEL_HEADING_DEPTH,
                max_list_depth,
                &|_| false,
                &mut items,
            );
            ChapterRender {
                category: root.category.name.clone(),
                heading_text: root.category.heading_text().to_string(),
                items,
            }
        })
        .collect();

    let mut loose = Vec::new();
    flatten_notes(&tree.branches, max_list_depth, &mut loose);

    SplitRender { chapters, loose }
}

/// True if a category subtree (itself or any descendant) has at least one note to publish.
fn category_has_notes(node: &CategoryNode) -> bool {
    !node.notes.is_empty() || node.children.iter().any(category_has_notes)
}

/// The configured nesting cap; a hand-edited 0 would make list items impossible, so at least 1.
fn max_list_depth(limits: &BookRenderConfig) -> u16 {
    limits.max_list_nesting_depth.max(1)
}

/// Same walk as `position_index::PositionWalk::visit_category`, which also skips hidden headings.
/// `heading_depth` is the number of shown ancestor headings (see `RenderItem::Heading::depth`).
fn flatten_category(
    node: &CategoryNode,
    heading_depth: u16,
    max_list_depth: u16,
    hides_category: &dyn Fn(&str) -> bool,
    items: &mut Vec<RenderItem>,
) {
    let shown = !hides_category(&node.category.name);
    if shown {
        let level = node.category.heading_level.clamp(1, MAX_HEADING_LEVEL);
        items.push(RenderItem::Heading {
            level,
            depth: heading_depth,
            text: node.category.heading_text().to_string(),
            category: node.category.name.clone(),
        });
    }
    flatten_notes(&node.notes, max_list_depth, items);
    let child_heading_depth = if shown {
        heading_depth + 1
    } else {
        heading_depth
    };
    for child in &node.children {
        flatten_category(
            child,
            child_heading_depth,
            max_list_depth,
            hides_category,
            items,
        );
    }
}

/// Depth-first preorder over a note forest. A list item under a list item nests one deeper, up
/// to `max_list_depth`; deeper items render at the cap as siblings. Iterative with an explicit stack: a book chain can be thousands
/// of notes long, and callers run on small-stack threads (Tauri main thread, REST/MCP workers).
fn flatten_notes(nodes: &[NoteNode], max_list_depth: u16, items: &mut Vec<RenderItem>) {
    // Pushed in reverse so the first sibling pops first, preserving document order.
    let mut pending: Vec<(&NoteNode, u16)> = nodes.iter().rev().map(|node| (node, 0)).collect();
    while let Some((node, parent_depth)) = pending.pop() {
        let is_list = node.join.is_list_item();
        let list_depth = if is_list {
            parent_depth.saturating_add(1).min(max_list_depth)
        } else {
            0
        };
        items.push(RenderItem::Note(rendered_note(node, list_depth)));
        // Children inherit this node's list depth only if this node is a list item.
        let child_parent_depth = if is_list { list_depth } else { 0 };
        pending.extend(
            node.children
                .iter()
                .rev()
                .map(|child| (child, child_parent_depth)),
        );
    }
}

fn rendered_note(node: &NoteNode, list_depth: u16) -> RenderedNote {
    let pin_locked = node.note.is_pin_locked();
    RenderedNote {
        id: node.note.id.clone(),
        title: node.note.title.clone(),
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
    // Content column of the latest list item at each depth (index 0 = depth 1), so a nested
    // item and every continuation line indent under their parent's text, not a fixed width.
    let mut list_content_columns: Vec<usize> = Vec::new();

    for item in items {
        let continues_list = matches!(item, RenderItem::Note(note) if note.list_depth > 0);
        if !continues_list {
            list_content_columns.clear();
        }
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
                    let anchor = anchored.then(|| note_anchor_inline(note));
                    push_list_item(
                        &mut out,
                        &mut list_content_columns,
                        note,
                        &content,
                        anchor.as_deref(),
                    );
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

/// Emit one list item with CommonMark continuation: every line after the marker line is
/// indented to the item's content column, so code fences, paragraphs, and nested blocks in the
/// note body stay inside the item instead of being collapsed or escaping the list.
fn push_list_item(
    out: &mut String,
    list_content_columns: &mut Vec<usize>,
    note: &RenderedNote,
    content: &str,
    anchor: Option<&str>,
) {
    let depth = usize::from(note.list_depth);
    list_content_columns.truncate(depth - 1);
    // A depth with no recorded parent (the parent list was interrupted by a non-list note)
    // falls back to the bullet width per missing level.
    while list_content_columns.len() < depth - 1 {
        let previous = list_content_columns.last().copied().unwrap_or(0);
        list_content_columns.push(previous + BULLET_MARKER.len() + 1);
    }
    let indent = list_content_columns.last().copied().unwrap_or(0);
    let marker = if note.numbered {
        NUMBERED_MARKER
    } else {
        BULLET_MARKER
    };
    let content_column = indent + marker.len() + 1;
    list_content_columns.push(content_column);

    let indent_text = " ".repeat(indent);
    let continuation_indent = " ".repeat(content_column);
    out.push_str(&indent_text);
    out.push_str(marker);
    out.push(' ');
    let mut lines = content.trim().lines();
    if let Some(anchor) = anchor {
        // The anchor gets its own line: an inline span glued to a fence, heading, or quote
        // marker would turn that block into paragraph text. Every such block may interrupt
        // the anchor's paragraph, so the body's first line keeps its meaning.
        out.push_str(anchor);
    } else if let Some(first_line) = lines.next() {
        out.push_str(first_line);
    }
    out.push('\n');
    for line in lines {
        if !line.trim().is_empty() {
            out.push_str(&continuation_indent);
            out.push_str(line);
        }
        out.push('\n');
    }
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
