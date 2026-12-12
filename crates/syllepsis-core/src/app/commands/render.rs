//! Rendering one note's markdown to HTML for Read and Book View, including cloze buttons and
//! titled note links (legacy `@<id>` mentions and bare note URLs resolved against the book).

use super::*;
use crate::app::note_link_targets::note_link_display_resolver;
use crate::note_links::link_note_references_for_display;

pub fn render_note_markdown(
    book: &Book,
    note_id: Option<&str>,
    markdown: Option<&str>,
    render_code_block: &dyn Fn(&str, &str) -> Option<String>,
) -> CoreResult<String> {
    let body = match (note_id, markdown) {
        (_, Some(markdown)) => markdown.to_string(),
        (Some(note_id), None) => get_note(book, note_id)?.body,
        (None, None) => String::new(),
    };
    let cleaned = dialect::strip_comments(&body);
    let with_clozes = renderable_cloze_markup(&cleaned);
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    // `- [ ]` / `- [x]` render as disabled checkboxes: Read and Book View show task state but
    // never toggle it, since a click there must not rewrite the note.
    options.insert(Options::ENABLE_TASKLISTS);
    // After the clozes: a mention inside `||...||` is then part of the button's raw HTML and stays
    // the hidden text, instead of turning into link markdown the reveal would show verbatim.
    let with_note_links = link_note_references_for_display(
        &with_clozes,
        options,
        &mut note_link_display_resolver(book),
    );
    let mut html = String::new();
    publish::push_html_with_plugins(&mut html, &with_note_links, options, render_code_block);
    Ok(html)
}

static CLOZE_MARKUP_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\|\|(.+?)\|\|").unwrap());

fn renderable_cloze_markup(markdown: &str) -> String {
    CLOZE_MARKUP_RE
        .replace_all(markdown, |captures: &regex::Captures<'_>| {
            let cloze = parse_cloze_markup_inner(&captures[1]);
            let label = cloze
                .hint
                .filter(|hint| !hint.trim().is_empty())
                .unwrap_or_else(|| "show".to_string());
            format!(
                "<button type=\"button\" class=\"syl-cloze\" data-hidden=\"{}\">{}</button>",
                escape_html_attr(&cloze.hidden),
                escape_html_text(&label)
            )
        })
        .into_owned()
}

struct ClozeMarkup {
    hidden: String,
    hint: Option<String>,
}

fn parse_cloze_markup_inner(inner: &str) -> ClozeMarkup {
    let remainder = match inner.split_once("::") {
        Some((group, rest))
            if !group.is_empty()
                && group
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '_') =>
        {
            rest
        }
        _ => inner,
    };
    match remainder.split_once('|') {
        Some((hidden, hint)) => ClozeMarkup {
            hidden: hidden.to_string(),
            hint: Some(hint.to_string()),
        },
        None => ClozeMarkup {
            hidden: remainder.to_string(),
            hint: None,
        },
    }
}

fn escape_html_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn escape_html_attr(value: &str) -> String {
    escape_html_text(value).replace('"', "&quot;")
}
