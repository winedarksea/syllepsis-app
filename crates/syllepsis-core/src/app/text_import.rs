//! Deterministic long-text import preview and commit.
//!
//! This deliberately stays below the LLM layer: the importer must preserve source text and make
//! every split reviewable before it writes notes.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

use crate::id::slugify;
use crate::model::PriorKind;

pub mod chunks;
pub mod commit;
pub mod commit_origin;
pub mod frontmatter;
pub mod keywords;
pub mod outline;
pub mod page_ranges;

pub use commit::{
    commit_text_import, TextImportCommitFailure, TextImportCommitRequest, TextImportPlacement,
    TextImportReport,
};
pub use commit_origin::{TextImportOriginRequest, TextImportSourceDetails};
pub use frontmatter::TextImportFrontmatter;
pub use page_ranges::{assign_page_ranges, SourcePageSpan};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum TextImportSplitMode {
    OneNote,
    NonEmptyLine,
    Paragraph,
    Smart,
    Outline,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct TextImportOptions {
    pub split_mode: TextImportSplitMode,
    pub detect_headings: bool,
    pub detect_lists: bool,
    pub detect_tables: bool,
    pub detect_code_blocks: bool,
    pub convert_indented_lists: bool,
    /// Outline mode: a subtree with at least this many lines is promoted to its own note.
    #[serde(default = "default_outline_promote_min_lines")]
    pub outline_promote_min_lines: usize,
    /// Outline mode: ...or at least this many characters.
    #[serde(default = "default_outline_promote_min_chars")]
    pub outline_promote_min_chars: usize,
    /// Outline mode: only nodes within this relative depth of their note root are promoted.
    /// `0` disables promotion entirely.
    #[serde(default = "default_outline_promote_max_depth")]
    pub outline_promote_max_depth: usize,
    /// Outline mode: a top-level node needs at least this many direct children to become a
    /// category section instead of a single note.
    #[serde(default = "default_outline_category_min_children")]
    pub outline_category_min_children: usize,
    /// Outline mode: merge consecutive childless top-level lines (between blank lines) into one
    /// bulleted note. Off imports one note per line.
    #[serde(default = "default_outline_group_loose_lines")]
    pub outline_group_loose_lines: bool,
}

fn default_outline_promote_min_lines() -> usize {
    6
}

fn default_outline_promote_min_chars() -> usize {
    400
}

fn default_outline_promote_max_depth() -> usize {
    3
}

fn default_outline_category_min_children() -> usize {
    2
}

fn default_outline_group_loose_lines() -> bool {
    true
}

impl Default for TextImportOptions {
    fn default() -> Self {
        TextImportOptions {
            split_mode: TextImportSplitMode::Smart,
            detect_headings: true,
            detect_lists: true,
            detect_tables: true,
            detect_code_blocks: true,
            convert_indented_lists: false,
            outline_promote_min_lines: default_outline_promote_min_lines(),
            outline_promote_min_chars: default_outline_promote_min_chars(),
            outline_promote_max_depth: default_outline_promote_max_depth(),
            outline_category_min_children: default_outline_category_min_children(),
            outline_group_loose_lines: default_outline_group_loose_lines(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum TextImportBlockKind {
    Paragraph,
    List,
    Table,
    Code,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum TextImportPriorPreviewTarget {
    None,
    PreviousImportedNote,
    Category,
    ExistingNote,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct TextImportPriorPreview {
    pub target: TextImportPriorPreviewTarget,
    pub target_label: Option<String>,
    pub kind: PriorKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct TextImportPreviewItem {
    pub index: usize,
    pub title: String,
    pub body: String,
    pub block_kind: TextImportBlockKind,
    pub category_context: Option<String>,
    pub intended_prior: Option<TextImportPriorPreview>,
    pub warnings: Vec<String>,
    /// Extra categories applied on commit beyond `category_context` (keyword/AI suggestions).
    #[serde(default)]
    pub categories: Vec<String>,
    /// Index of the preview item this note was promoted out of (outline mode).
    #[serde(default)]
    pub parent_index: Option<usize>,
    /// UI indent level for promoted notes (0 for regular items).
    #[serde(default)]
    pub depth: u8,
    /// First and last source page (1-based, inclusive) this item's text came from. Only a paged
    /// source (a PDF plugin import) sets them; see [`page_ranges::assign_page_ranges`].
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub page_start: Option<u32>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub page_end: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct TextImportCategoryPreview {
    pub name: String,
    pub long_name: String,
    pub heading_level: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct TextImportPreview {
    pub items: Vec<TextImportPreviewItem>,
    pub categories: Vec<TextImportCategoryPreview>,
    pub warnings: Vec<String>,
    /// Frontmatter detected at the top of the source, applied to every note on commit.
    #[serde(default)]
    pub frontmatter: Option<TextImportFrontmatter>,
}

#[derive(Debug, Clone)]
struct ParsedBlock {
    title: String,
    body: String,
    kind: TextImportBlockKind,
    category_context: Option<String>,
    prior_kind: PriorKind,
    warnings: Vec<String>,
}

#[derive(Debug, Clone)]
struct HeadingContext {
    name: String,
}

pub fn preview_text_import(source_text: &str, options: &TextImportOptions) -> TextImportPreview {
    let normalized = source_text.replace("\r\n", "\n").replace('\r', "\n");
    // Strip any leading Obsidian frontmatter before splitting so it never becomes a note; its
    // mapped fields are attached to the preview and applied to every note on commit.
    let (frontmatter, normalized, mut fm_warnings) = frontmatter::extract_frontmatter(&normalized);
    let (blocks, categories, warnings) = match options.split_mode {
        TextImportSplitMode::OneNote => parse_one_note(&normalized, options),
        TextImportSplitMode::NonEmptyLine => parse_non_empty_lines(&normalized, options),
        TextImportSplitMode::Paragraph => parse_paragraphs(&normalized, options),
        TextImportSplitMode::Smart => parse_smart_blocks(&normalized, options),
        // The outline parser assigns priors itself (each section starts its own chain), so it
        // returns finished preview items instead of blocks for the mapping loop below.
        TextImportSplitMode::Outline => {
            let (items, categories, mut warnings) = outline::parse_outline(&normalized, options);
            fm_warnings.append(&mut warnings);
            return TextImportPreview {
                items,
                categories,
                warnings: fm_warnings,
                frontmatter,
            };
        }
    };

    let items = blocks
        .into_iter()
        .enumerate()
        .map(|(index, block)| {
            let target = if index == 0 {
                block
                    .category_context
                    .as_ref()
                    .map(|category| TextImportPriorPreview {
                        target: TextImportPriorPreviewTarget::Category,
                        target_label: Some(category.clone()),
                        kind: PriorKind::NewParagraph,
                    })
            } else {
                Some(TextImportPriorPreview {
                    target: TextImportPriorPreviewTarget::PreviousImportedNote,
                    target_label: None,
                    kind: block.prior_kind,
                })
            };
            TextImportPreviewItem {
                index,
                title: block.title,
                body: block.body,
                block_kind: block.kind,
                category_context: block.category_context,
                intended_prior: target,
                warnings: block.warnings,
                categories: Vec::new(),
                parent_index: None,
                depth: 0,
                page_start: None,
                page_end: None,
            }
        })
        .collect();

    fm_warnings.extend(warnings);
    TextImportPreview {
        items,
        categories,
        warnings: fm_warnings,
        frontmatter,
    }
}

fn parse_one_note(
    text: &str,
    options: &TextImportOptions,
) -> (
    Vec<ParsedBlock>,
    Vec<TextImportCategoryPreview>,
    Vec<String>,
) {
    let mut categories = Vec::new();
    let heading = first_heading(text).filter(|_| options.detect_headings);
    if let Some((level, long_name)) = heading.clone() {
        categories.push(category_preview(&long_name, level));
    }
    let title = heading
        .map(|(_, heading)| heading)
        .or_else(|| first_content_line(text))
        .unwrap_or_else(|| "Imported text".to_string());
    let block = ParsedBlock {
        title: title_from_text(&title),
        body: maybe_convert_indented_lists(text.trim(), options),
        kind: TextImportBlockKind::Paragraph,
        category_context: None,
        prior_kind: PriorKind::NewParagraph,
        warnings: Vec::new(),
    };
    (non_empty_blocks(vec![block]), categories, Vec::new())
}

fn parse_non_empty_lines(
    text: &str,
    options: &TextImportOptions,
) -> (
    Vec<ParsedBlock>,
    Vec<TextImportCategoryPreview>,
    Vec<String>,
) {
    let mut categories = Vec::new();
    let mut current_heading: Option<HeadingContext> = None;
    let mut blocks = Vec::new();

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if options.detect_headings {
            if let Some(heading) = parse_heading(trimmed) {
                current_heading = Some(heading_context(heading.0, &heading.1));
                categories.push(category_preview(&heading.1, heading.0));
                continue;
            }
        }
        let body = maybe_convert_indented_lists(trimmed, options);
        blocks.push(ParsedBlock {
            title: title_from_text(trimmed),
            body,
            kind: line_kind(trimmed, options),
            category_context: current_heading.as_ref().map(|h| h.name.clone()),
            prior_kind: line_prior_kind(trimmed, options),
            warnings: Vec::new(),
        });
    }

    (blocks, dedupe_categories(categories), Vec::new())
}

fn parse_paragraphs(
    text: &str,
    options: &TextImportOptions,
) -> (
    Vec<ParsedBlock>,
    Vec<TextImportCategoryPreview>,
    Vec<String>,
) {
    parse_blocks(text, options, false)
}

fn parse_smart_blocks(
    text: &str,
    options: &TextImportOptions,
) -> (
    Vec<ParsedBlock>,
    Vec<TextImportCategoryPreview>,
    Vec<String>,
) {
    parse_blocks(text, options, true)
}

fn parse_blocks(
    text: &str,
    options: &TextImportOptions,
    split_list_items: bool,
) -> (
    Vec<ParsedBlock>,
    Vec<TextImportCategoryPreview>,
    Vec<String>,
) {
    let lines: Vec<&str> = text.lines().collect();
    let mut blocks = Vec::new();
    let mut categories = Vec::new();
    let mut warnings = Vec::new();
    let mut current_heading: Option<HeadingContext> = None;
    let mut i = 0;

    while i < lines.len() {
        if lines[i].trim().is_empty() {
            i += 1;
            continue;
        }

        if options.detect_headings {
            if let Some((level, heading)) = parse_heading(lines[i].trim()) {
                current_heading = Some(heading_context(level, &heading));
                categories.push(category_preview(&heading, level));
                i += 1;
                continue;
            }
        }

        if options.detect_code_blocks && is_fence_start(lines[i]) {
            let (body, next, closed) = collect_code_block(&lines, i);
            let mut block_warnings = Vec::new();
            if !closed {
                block_warnings
                    .push("Code fence was not closed; imported through end of text.".to_string());
            }
            blocks.push(block_from_body(
                body,
                TextImportBlockKind::Code,
                current_heading.as_ref(),
                PriorKind::NewParagraph,
                block_warnings,
            ));
            i = next;
            continue;
        }

        if options.detect_tables && is_table_start(&lines, i) {
            let (body, next) = collect_while(&lines, i, |line| {
                line.trim().contains('|') && !line.trim().is_empty()
            });
            blocks.push(block_from_body(
                body,
                TextImportBlockKind::Table,
                current_heading.as_ref(),
                PriorKind::NewParagraph,
                Vec::new(),
            ));
            i = next;
            continue;
        }

        if options.detect_lists && is_list_line(lines[i], options.convert_indented_lists) {
            let (body, next) = collect_while(&lines, i, |line| {
                line.trim().is_empty() || is_list_line(line, options.convert_indented_lists)
            });
            if split_list_items {
                blocks.extend(split_list_block(&body, options, current_heading.as_ref()));
            } else {
                blocks.push(block_from_body(
                    maybe_convert_indented_lists(&body, options),
                    TextImportBlockKind::List,
                    current_heading.as_ref(),
                    PriorKind::NewParagraph,
                    Vec::new(),
                ));
            }
            i = next;
            continue;
        }

        let (body, next) = collect_paragraph(&lines, i, options);
        if body.trim().contains('|') && !options.detect_tables {
            warnings.push(
                "Table-looking text was imported as a paragraph because table detection is off."
                    .to_string(),
            );
        }
        blocks.push(block_from_body(
            maybe_convert_indented_lists(&body, options),
            TextImportBlockKind::Paragraph,
            current_heading.as_ref(),
            PriorKind::NewParagraph,
            Vec::new(),
        ));
        i = next;
    }

    (
        non_empty_blocks(blocks),
        dedupe_categories(categories),
        warnings,
    )
}

fn block_from_body(
    body: String,
    kind: TextImportBlockKind,
    heading: Option<&HeadingContext>,
    prior_kind: PriorKind,
    warnings: Vec<String>,
) -> ParsedBlock {
    ParsedBlock {
        title: title_from_text(&body),
        body,
        kind,
        category_context: heading.map(|h| h.name.clone()),
        prior_kind,
        warnings,
    }
}

fn split_list_block(
    body: &str,
    options: &TextImportOptions,
    heading: Option<&HeadingContext>,
) -> Vec<ParsedBlock> {
    let normalized = maybe_convert_indented_lists(body, options);
    let mut blocks = Vec::new();
    for line in normalized.lines().filter(|line| !line.trim().is_empty()) {
        let kind = if is_numbered_list_line(line) {
            PriorKind::NumberedList
        } else {
            PriorKind::BulletPoint
        };
        blocks.push(block_from_body(
            line.trim().to_string(),
            TextImportBlockKind::List,
            heading,
            kind,
            Vec::new(),
        ));
    }
    blocks
}

fn collect_code_block(lines: &[&str], start: usize) -> (String, usize, bool) {
    let Some(fence) = fence_marker(lines[start]) else {
        return (lines[start].to_string(), start + 1, false);
    };
    let mut body = Vec::new();
    body.push(lines[start]);
    let mut i = start + 1;
    while i < lines.len() {
        body.push(lines[i]);
        if fence_closes(lines[i], fence) {
            return (body.join("\n"), i + 1, true);
        }
        i += 1;
    }
    (body.join("\n"), lines.len(), false)
}

fn collect_paragraph(lines: &[&str], start: usize, options: &TextImportOptions) -> (String, usize) {
    let mut body = Vec::new();
    let mut i = start;
    while i < lines.len() {
        let trimmed = lines[i].trim();
        if trimmed.is_empty()
            || (options.detect_headings && parse_heading(trimmed).is_some())
            || (options.detect_code_blocks && is_fence_start(lines[i]))
            || (options.detect_tables && is_table_start(lines, i))
            || (options.detect_lists && is_list_line(lines[i], options.convert_indented_lists))
        {
            break;
        }
        body.push(lines[i]);
        i += 1;
    }
    (body.join("\n"), i)
}

fn collect_while<F>(lines: &[&str], start: usize, predicate: F) -> (String, usize)
where
    F: Fn(&str) -> bool,
{
    let mut body = Vec::new();
    let mut i = start;
    while i < lines.len() && predicate(lines[i]) {
        body.push(lines[i]);
        i += 1;
    }
    (body.join("\n"), i)
}

fn non_empty_blocks(blocks: Vec<ParsedBlock>) -> Vec<ParsedBlock> {
    blocks
        .into_iter()
        .filter(|block| !block.body.trim().is_empty())
        .collect()
}

fn parse_heading(line: &str) -> Option<(u8, String)> {
    let hashes = line.chars().take_while(|c| *c == '#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = line.get(hashes..)?.trim();
    if rest.is_empty()
        || !line
            .as_bytes()
            .get(hashes)
            .is_some_and(u8::is_ascii_whitespace)
    {
        return None;
    }
    Some((hashes as u8, strip_closing_hash_sequence(rest).to_string()))
}

/// CommonMark only treats trailing `#`s as a closing sequence when a space or tab precedes them
/// (`# Title ##`). Stripping them unconditionally mangled `# Learning C#` into "Learning C".
/// `content` is already trimmed; the result is trimmed too.
fn strip_closing_hash_sequence(content: &str) -> &str {
    let without_trailing_hashes = content.trim_end_matches('#');
    if without_trailing_hashes.len() == content.len() {
        return content;
    }
    // A heading made only of hashes ("# #") is empty, not a title of "#".
    if without_trailing_hashes.is_empty() {
        return "";
    }
    if without_trailing_hashes.ends_with([' ', '\t']) {
        return without_trailing_hashes.trim_end();
    }
    content
}

fn first_heading(text: &str) -> Option<(u8, String)> {
    text.lines().find_map(|line| parse_heading(line.trim()))
}

fn first_content_line(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(ToString::to_string)
}

/// Longest title taken from a note's first line.
const TITLE_FROM_TEXT_MAX_CHARS: usize = 72;

/// `text` cut after the last whole word that fits, with an ellipsis. Cutting inside a word made two
/// different imports read the same. A first word longer than the limit is cut where it is.
fn shortened_at_word(text: &str, max_chars: usize) -> String {
    let Some((limit, _)) = text.char_indices().nth(max_chars) else {
        return text.to_string();
    };
    let cut = if text[limit..].starts_with(char::is_whitespace) {
        limit
    } else {
        text[..limit].rfind(char::is_whitespace).unwrap_or(limit)
    };
    // "session…", not "session.…".
    let ends_mid_sentence =
        |character: char| character.is_whitespace() || ".,;:".contains(character);
    format!("{}…", text[..cut].trim_end_matches(ends_mid_sentence))
}

fn title_from_text(text: &str) -> String {
    let first = first_content_line(text).unwrap_or_else(|| "Imported text".to_string());
    let stripped = strip_markdown_prefix(&first);
    let compact = stripped.split_whitespace().collect::<Vec<_>>().join(" ");
    let title = shortened_at_word(&compact, TITLE_FROM_TEXT_MAX_CHARS);
    if title.is_empty() {
        "Imported text".to_string()
    } else {
        title
    }
}

fn strip_markdown_prefix(line: &str) -> String {
    let trimmed = line.trim();
    if let Some((_, heading)) = parse_heading(trimmed) {
        return heading;
    }
    if let Some(rest) = strip_bullet_marker(trimmed) {
        return rest.to_string();
    }
    if let Some(rest) = strip_numbered_marker(trimmed) {
        return rest.to_string();
    }
    trimmed.trim_matches('`').to_string()
}

fn line_kind(line: &str, options: &TextImportOptions) -> TextImportBlockKind {
    if options.detect_tables && line.contains('|') {
        TextImportBlockKind::Table
    } else if options.detect_lists && is_list_line(line, options.convert_indented_lists) {
        TextImportBlockKind::List
    } else if options.detect_code_blocks && is_fence_start(line) {
        TextImportBlockKind::Code
    } else {
        TextImportBlockKind::Paragraph
    }
}

fn line_prior_kind(line: &str, options: &TextImportOptions) -> PriorKind {
    if options.detect_lists && is_numbered_list_line(line) {
        PriorKind::NumberedList
    } else if options.detect_lists && is_list_line(line, options.convert_indented_lists) {
        PriorKind::BulletPoint
    } else {
        PriorKind::NewParagraph
    }
}

fn is_fence_start(line: &str) -> bool {
    fence_marker(line).is_some()
}

#[derive(Debug, Clone, Copy)]
struct FenceMarker {
    ch: char,
    len: usize,
}

fn fence_marker(line: &str) -> Option<FenceMarker> {
    let trimmed = line.trim_start();
    let ch = trimmed.chars().next()?;
    if ch != '`' && ch != '~' {
        return None;
    }
    let len = trimmed.chars().take_while(|c| *c == ch).count();
    if len < 3 {
        return None;
    }
    if ch == '`' || ch == '~' {
        Some(FenceMarker { ch, len })
    } else {
        None
    }
}

fn fence_closes(line: &str, opener: FenceMarker) -> bool {
    let trimmed = line.trim_start();
    let close_len = trimmed.chars().take_while(|c| *c == opener.ch).count();
    if close_len < opener.len {
        return false;
    }
    trimmed
        .chars()
        .skip(close_len)
        .all(|ch| ch.is_ascii_whitespace())
}

fn is_table_start(lines: &[&str], index: usize) -> bool {
    if index + 1 >= lines.len() {
        return false;
    }
    let header = lines[index].trim();
    let separator = lines[index + 1].trim();
    header.contains('|') && is_table_separator(separator)
}

fn is_table_separator(line: &str) -> bool {
    let trimmed = line.trim_matches('|').trim();
    !trimmed.is_empty()
        && trimmed.split('|').all(|cell| {
            let cell = cell.trim();
            cell.len() >= 3
                && cell
                    .chars()
                    .all(|c| c == '-' || c == ':' || c.is_whitespace())
        })
}

fn is_list_line(line: &str, allow_indented_outline: bool) -> bool {
    let trimmed = line.trim_start();
    strip_bullet_marker(trimmed).is_some()
        || strip_numbered_marker(trimmed).is_some()
        || (allow_indented_outline && is_indented_outline_line(line))
}

fn is_numbered_list_line(line: &str) -> bool {
    strip_numbered_marker(line.trim_start()).is_some()
}

fn strip_bullet_marker(line: &str) -> Option<&str> {
    let mut chars = line.chars();
    let marker = chars.next()?;
    if !matches!(marker, '-' | '*' | '+') {
        return None;
    }
    let rest = chars.as_str();
    rest.chars()
        .next()
        .filter(|c| c.is_whitespace())
        .map(|_| rest.trim())
}

fn strip_numbered_marker(line: &str) -> Option<&str> {
    let digit_count = line.chars().take_while(|c| c.is_ascii_digit()).count();
    if digit_count == 0 {
        return None;
    }
    let rest = line.get(digit_count..)?;
    let rest = rest.strip_prefix('.')?;
    rest.chars()
        .next()
        .filter(|c| c.is_whitespace())
        .map(|_| rest.trim())
}

fn is_indented_outline_line(line: &str) -> bool {
    let leading_spaces = line.chars().take_while(|c| *c == ' ' || *c == '\t').count();
    leading_spaces > 0 && !line.trim().is_empty()
}

fn maybe_convert_indented_lists(text: &str, options: &TextImportOptions) -> String {
    if !options.convert_indented_lists {
        return text.to_string();
    }
    text.lines()
        .map(|line| {
            if is_indented_outline_line(line) && !is_list_line(line, false) {
                let indent = line
                    .chars()
                    .take_while(|c| *c == ' ' || *c == '\t')
                    .collect::<String>();
                format!("{indent}- {}", line.trim())
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn heading_context(level: u8, long_name: &str) -> HeadingContext {
    let preview = category_preview(long_name, level);
    HeadingContext { name: preview.name }
}

fn category_preview(long_name: &str, level: u8) -> TextImportCategoryPreview {
    let mut name = slugify(long_name);
    if name.is_empty() {
        name = "imported-section".to_string();
    }
    TextImportCategoryPreview {
        name,
        long_name: long_name.trim().to_string(),
        heading_level: level.clamp(1, 6),
    }
}

fn dedupe_categories(categories: Vec<TextImportCategoryPreview>) -> Vec<TextImportCategoryPreview> {
    let mut seen = HashSet::new();
    categories
        .into_iter()
        .filter(|category| seen.insert(category.name.clone()))
        .collect()
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_commit_atomicity;
#[cfg(test)]
mod tests_commit_origin;
#[cfg(test)]
mod tests_import_text_preservation;
