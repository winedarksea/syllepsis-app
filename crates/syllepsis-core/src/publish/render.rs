//! Markdown→HTML rendering for the published site, the standalone HTML export, and the in-app
//! note preview. One event-stream pipeline serves all three; a [`MarkdownRenderPolicy`] per
//! surface decides what raw HTML and which link schemes survive ([`super::render_safety`]).

use pulldown_cmark::{html, CodeBlockKind, CowStr, Event, Options, Parser, Tag, TagEnd};

use super::links::{self, LinkMap};
use super::render_safety::{
    is_allowed_image_source, is_allowed_link_destination, neutralize_raw_html,
    sanitize_plugin_html, scrub_unpublished_bare_note_urls, strip_heading_attributes,
    MarkdownRenderPolicy,
};
use super::UNPUBLISHED_NOTE_LINK_PLACEHOLDER;
use crate::config::PageMode;
use crate::note_links::{parse_note_link_url, HeadingSlugAllocator};

/// Maps an image source (e.g. `assets/x.png`) to a self-contained replacement such as a `data:`
/// URI, or `None` to keep the source as written.
pub type InlineImageSource<'a> = &'a dyn Fn(&str) -> Option<String>;

/// Render the book view (already linearized to markdown) as a single self-contained, read-only
/// HTML page. Styling is inlined so the published file needs no external assets.
pub fn render_site(title: &str, body_markdown: &str) -> String {
    render_site_with_plugins(title, body_markdown, &|_, _| None)
}

/// Like [`render_site`] but routes fenced code blocks through `render_code_block`. If it returns
/// `Some(html)`, that HTML is sanitized and wrapped in host-owned code-block chrome; `None` falls
/// back to standard pulldown_cmark rendering.
pub fn render_site_with_plugins(
    title: &str,
    body_markdown: &str,
    render_code_block: &dyn Fn(&str, &str) -> Option<String>,
) -> String {
    let mut body_html = String::new();
    push_html_with_policy(
        &mut body_html,
        body_markdown,
        Options::all(),
        render_code_block,
        None,
        None,
        MarkdownRenderPolicy::STANDALONE_EXPORT,
    );
    let escaped_title = escape_html(title);
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
<title>{escaped_title}</title>\n<style>{STYLE}</style>\n</head>\n<body>\n\
<main class=\"book\">\n<h1 class=\"book-title\">{escaped_title}</h1>\n{body_html}</main>\n\
</body>\n</html>\n"
    )
}

/// Build a standalone export HTML document (wider layout, slightly different styles from the
/// publish template). Uses Tables + Strikethrough extensions; comments already stripped by caller.
/// Raw HTML in notes renders as text: the file is meant to be shared.
pub fn build_export_html(
    title: &str,
    body_markdown: &str,
    render_code_block: &dyn Fn(&str, &str) -> Option<String>,
    inline_image_source: InlineImageSource,
    icon_href: Option<&str>,
) -> String {
    let mut body_html = String::new();
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_TABLES);
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    push_html_with_policy(
        &mut body_html,
        body_markdown,
        opts,
        render_code_block,
        None,
        Some(inline_image_source),
        MarkdownRenderPolicy::STANDALONE_EXPORT,
    );
    let escaped_title = escape_html(title);
    let icon_link = super::favicon::icon_link_tag(icon_href);
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n\
<meta charset=\"UTF-8\">\n\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\">\n\
<title>{escaped_title}</title>\n\
{icon_link}<style>\n\
body {{ font-family: Georgia, serif; max-width: 800px; margin: 40px auto; padding: 0 24px; line-height: 1.7; color: #1a1a1a; }}\n\
h1, h2, h3, h4 {{ font-family: inherit; margin: 1.4em 0 0.4em; }}\n\
blockquote {{ border-left: 3px solid #ccc; margin: 1em 0; padding-left: 1em; color: #555; }}\n\
code {{ font-family: monospace; background: #f4f4f4; padding: 1px 4px; border-radius: 3px; }}\n\
pre {{ background: #f4f4f4; padding: 12px; border-radius: 4px; overflow-x: auto; }}\n\
</style>\n</head>\n<body>\n<h1>{escaped_title}</h1>\n{body_html}\n</body>\n</html>"
    )
}

/// In-app note preview rendering: fenced code blocks go through `render_code_block` (output
/// sanitized), raw HTML passes through (cloze buttons are injected as raw HTML), `syllepsis:`
/// links are kept, and dangerous link schemes render as label only. No heading ids.
pub fn push_html_with_plugins<'a>(
    output: &mut String,
    markdown: &'a str,
    options: Options,
    render_code_block: &dyn Fn(&str, &str) -> Option<String>,
) {
    push_html_with_policy(
        output,
        markdown,
        options,
        render_code_block,
        None,
        None,
        MarkdownRenderPolicy::IN_APP_PREVIEW,
    );
}

/// What a publish page needs to rewrite internal `syllepsis://note/` links relative to itself.
pub struct LinkRewriteContext<'a> {
    pub link_map: &'a LinkMap,
    /// This page's own site-root-relative path (e.g. `index.html`, `chapters/kitchen.html`).
    pub current_page: &'a str,
    pub mode: PageMode,
}

impl LinkRewriteContext<'_> {
    /// `dest_url` re-based for this page when it is an `assets/...` path, else unchanged.
    fn rebase_asset<'a>(&self, dest_url: CowStr<'a>) -> CowStr<'a> {
        match links::asset_href_for_page(self.current_page, &dest_url) {
            Some(rebased) => rebased.into(),
            None => dest_url,
        }
    }

    fn resolve(&self, note_ref: &str, fragment: Option<&str>) -> Option<String> {
        links::resolve_link(
            self.link_map,
            self.current_page,
            note_ref,
            fragment,
            self.mode,
        )
    }
}

/// Published-site rendering. With `link_ctx` present:
/// - raw HTML renders as text, except the host's own note anchors;
/// - `syllepsis://note/<id>[#fragment]` links resolve to relative hrefs via `link_ctx.link_map`;
///   a link to an unpublished note (and any bare `syllepsis://note/` URL to one) renders as
///   [`UNPUBLISHED_NOTE_LINK_PLACEHOLDER`] — never its label, which may be the note's title;
/// - other link destinations are limited to http(s), mailto, relative, and fragments;
/// - `assets/...` link and image targets are re-based for the page's depth (the publish copies
///   them to the site root);
/// - every heading without an id gets a unique one ([`HeadingSlugAllocator`], the note-link heading slug rule).
///
/// `link_ctx: None` behaves exactly like [`push_html_with_plugins`].
pub fn push_html_for_publish<'a>(
    output: &mut String,
    markdown: &'a str,
    options: Options,
    render_code_block: &dyn Fn(&str, &str) -> Option<String>,
    link_ctx: Option<&LinkRewriteContext>,
) {
    let policy = if link_ctx.is_some() {
        MarkdownRenderPolicy::PUBLISHED_SITE
    } else {
        MarkdownRenderPolicy::IN_APP_PREVIEW
    };
    push_html_with_policy(
        output,
        markdown,
        options,
        render_code_block,
        link_ctx,
        None,
        policy,
    );
}

/// How an open link/image tag was handled, so its matching end tag is treated the same way.
#[derive(Clone, Copy, PartialEq, Eq)]
enum OpenTagTreatment {
    Emitted,
    /// Tag dropped; inner content (label / alt text) renders as plain text.
    LabelOnly,
    /// Tag and inner content replaced by the unpublished placeholder.
    Suppressed,
}

// `pub(super)` so the publish tests can exercise a policy the named surfaces don't use.
pub(super) fn push_html_with_policy<'a>(
    output: &mut String,
    markdown: &'a str,
    options: Options,
    render_code_block: &dyn Fn(&str, &str) -> Option<String>,
    link_ctx: Option<&LinkRewriteContext>,
    inline_image_source: Option<InlineImageSource>,
    policy: MarkdownRenderPolicy,
) {
    let mut source_events: Vec<Event<'a>> = Parser::new_ext(markdown, options).collect();
    if policy.escape_raw_html {
        source_events = neutralize_raw_html(source_events, policy.keep_host_note_anchors);
        source_events = strip_heading_attributes(source_events);
    }
    let is_published_note = |id: &str| link_ctx.is_some_and(|ctx| ctx.resolve(id, None).is_some());
    // Bare unpublished-note URLs are scrubbed from every text-bearing event a publish emits:
    // plain text, inline code, and code blocks (before a plugin sees them).
    let scrub_if_publishing = |text: CowStr<'a>| -> CowStr<'a> {
        if link_ctx.is_some() {
            scrub_unpublished_bare_note_urls(
                text,
                &is_published_note,
                UNPUBLISHED_NOTE_LINK_PLACEHOLDER,
            )
        } else {
            text
        }
    };

    let mut in_code: Option<String> = None; // Some(language) while buffering a fenced block
    let mut code_buf = String::new();
    let mut events: Vec<Event<'a>> = Vec::new();
    let mut heading_start_idx: Option<usize> = None;
    let mut heading_text = String::new();
    let mut heading_ids = HeadingSlugAllocator::new();
    let mut open_links: Vec<OpenTagTreatment> = Vec::new();
    let mut open_images: Vec<OpenTagTreatment> = Vec::new();

    for event in source_events {
        if in_code.is_some() {
            match event {
                Event::Text(text) => code_buf.push_str(&text),
                Event::End(TagEnd::CodeBlock) => {
                    let lang = in_code.take().unwrap_or_default();
                    let code = scrub_if_publishing(std::mem::take(&mut code_buf).into());
                    events.extend(code_block_events(lang, code.to_string(), render_code_block));
                }
                _ => {} // ignore other events while buffering code
            }
            continue;
        }
        // Inside an unpublished-note link everything up to its end tag is replaced.
        if open_links.last() == Some(&OpenTagTreatment::Suppressed) {
            if matches!(event, Event::End(TagEnd::Link)) {
                open_links.pop();
            }
            continue;
        }

        match event {
            Event::Start(Tag::CodeBlock(kind)) => {
                in_code = Some(match &kind {
                    CodeBlockKind::Fenced(l) => l.to_string(),
                    CodeBlockKind::Indented => String::new(),
                });
                code_buf.clear();
            }
            Event::Start(Tag::Heading {
                level,
                id,
                classes,
                attrs,
            }) if link_ctx.is_some() => {
                heading_text.clear();
                events.push(Event::Start(Tag::Heading {
                    level,
                    id,
                    classes,
                    attrs,
                }));
                heading_start_idx = Some(events.len() - 1);
            }
            Event::End(TagEnd::Heading(level)) if heading_start_idx.is_some() => {
                let Some(idx) = heading_start_idx.take() else {
                    continue;
                };
                if let Event::Start(Tag::Heading {
                    level: heading_level,
                    id,
                    classes,
                    attrs,
                }) = events[idx].clone()
                {
                    let final_id = id.unwrap_or_else(|| heading_ids.assign(&heading_text).into());
                    events[idx] = Event::Start(Tag::Heading {
                        level: heading_level,
                        id: Some(final_id),
                        classes,
                        attrs,
                    });
                }
                events.push(Event::End(TagEnd::Heading(level)));
            }
            Event::Text(text) => {
                let text = scrub_if_publishing(text);
                if heading_start_idx.is_some() {
                    heading_text.push_str(&text);
                }
                events.push(Event::Text(text));
            }
            Event::Code(text) => {
                let text = scrub_if_publishing(text);
                if heading_start_idx.is_some() {
                    heading_text.push_str(&text);
                }
                events.push(Event::Code(text));
            }
            Event::SoftBreak if policy.soft_breaks_as_hard_breaks => {
                events.push(Event::HardBreak);
            }
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            }) => {
                let note_link = link_ctx.and_then(|ctx| {
                    parse_note_link_url(&dest_url)
                        .map(|parsed| (ctx, parsed.note_ref, parsed.heading_slug))
                });
                let treatment = match note_link {
                    Some((ctx, note_ref, fragment)) => match ctx.resolve(note_ref, fragment) {
                        Some(href) => {
                            events.push(Event::Start(Tag::Link {
                                link_type,
                                dest_url: href.into(),
                                title,
                                id,
                            }));
                            OpenTagTreatment::Emitted
                        }
                        None => {
                            if heading_start_idx.is_some() {
                                heading_text.push_str(UNPUBLISHED_NOTE_LINK_PLACEHOLDER);
                            }
                            events.push(Event::Text(UNPUBLISHED_NOTE_LINK_PLACEHOLDER.into()));
                            OpenTagTreatment::Suppressed
                        }
                    },
                    None if is_allowed_link_destination(
                        &dest_url,
                        policy.allow_app_scheme_links,
                    ) =>
                    {
                        let dest_url = match link_ctx {
                            Some(ctx) => ctx.rebase_asset(dest_url),
                            None => dest_url,
                        };
                        events.push(Event::Start(Tag::Link {
                            link_type,
                            dest_url,
                            title,
                            id,
                        }));
                        OpenTagTreatment::Emitted
                    }
                    None => OpenTagTreatment::LabelOnly,
                };
                open_links.push(treatment);
            }
            Event::End(TagEnd::Link) => {
                if open_links.pop() == Some(OpenTagTreatment::Emitted) {
                    events.push(Event::End(TagEnd::Link));
                }
            }
            Event::Start(Tag::Image {
                link_type,
                dest_url,
                title,
                id,
            }) => {
                // Inlining happens after the source check: a rewritten `data:` URI would not pass it.
                if is_allowed_image_source(&dest_url) {
                    let dest_url = match (inline_image_source, link_ctx) {
                        (Some(inline), _) => match inline(&dest_url) {
                            Some(data_uri) => data_uri.into(),
                            None => dest_url,
                        },
                        (None, Some(ctx)) => ctx.rebase_asset(dest_url),
                        (None, None) => dest_url,
                    };
                    events.push(Event::Start(Tag::Image {
                        link_type,
                        dest_url,
                        title,
                        id,
                    }));
                    open_images.push(OpenTagTreatment::Emitted);
                } else {
                    open_images.push(OpenTagTreatment::LabelOnly);
                }
            }
            Event::End(TagEnd::Image) => {
                if open_images.pop() == Some(OpenTagTreatment::Emitted) {
                    events.push(Event::End(TagEnd::Image));
                }
            }
            other => events.push(other),
        }
    }

    html::push_html(output, events.into_iter());
}

/// Events for one buffered fenced/indented code block: sanitized plugin HTML in host chrome when
/// a plugin claims the language, else the standard `<pre><code>` events.
fn code_block_events<'a>(
    lang: String,
    code: String,
    render_code_block: &dyn Fn(&str, &str) -> Option<String>,
) -> Vec<Event<'a>> {
    if let Some(plugin_html) = render_code_block(&lang, code.trim_end_matches('\n')) {
        return vec![Event::Html(
            wrap_plugin_code_block_html(&lang, &sanitize_plugin_html(&plugin_html)).into(),
        )];
    }
    let kind = if lang.is_empty() {
        CodeBlockKind::Indented
    } else {
        CodeBlockKind::Fenced(lang.into())
    };
    vec![
        Event::Start(Tag::CodeBlock(kind)),
        Event::Text(code.into()),
        Event::End(TagEnd::CodeBlock),
    ]
}

fn wrap_plugin_code_block_html(language: &str, sanitized_plugin_html: &str) -> String {
    format!(
        "<div class=\"syl-plugin-render syl-plugin-render--code-block\" data-language=\"{}\">{}</div>",
        escape_html(language),
        sanitized_plugin_html
    )
}

/// Minimal, dependency-free reading styles for the published page. `pub(crate)` so
/// [`super::site::render_page`] can share it rather than drifting a second copy.
pub(crate) const STYLE: &str = "\
:root{color-scheme:light dark}\
body{margin:0;background:#faf9f7;color:#1a1a1a;font:1.05rem/1.7 Georgia,'Times New Roman',serif}\
@media(prefers-color-scheme:dark){body{background:#16181c;color:#e7e5e2}}\
.book{max-width:42rem;margin:0 auto;padding:3rem 1.5rem 6rem}\
.book-title{font-size:2.2rem;line-height:1.2;margin:0 0 2rem}\
h1,h2,h3,h4{line-height:1.25;margin:2.4rem 0 .8rem}\
p{margin:0 0 1.1rem}\
code{font-family:ui-monospace,monospace;font-size:.92em}\
blockquote{margin:1.1rem 0;padding-left:1rem;border-left:3px solid #c9c4bd;color:#555}\
table{border-collapse:collapse;width:100%;margin:1.1rem 0}\
th,td{border:1px solid #c9c4bd;padding:.4rem .6rem;text-align:left}\
img{max-width:100%;height:auto}\
input[type=checkbox]{margin-right:.4rem}\
hr{border:none;border-top:1px solid #c9c4bd;margin:2rem 0}\
a{color:#2a5db0}\
@media(prefers-color-scheme:dark){a{color:#8ab4f8}th,td,blockquote,hr{border-color:#3a3d42}}\
pre{overflow-x:auto;padding:.8rem 1rem;background:rgba(0,0,0,.04);border-radius:6px}\
@media(prefers-color-scheme:dark){pre{background:rgba(255,255,255,.06)}}\
.site-header{max-width:42rem;margin:0 auto;padding:1.2rem 1.5rem 0}\
.site-title-link{font-weight:600;text-decoration:none;color:inherit}\
.page-nav{max-width:42rem;margin:0 auto;padding:1rem 1.5rem 3rem;display:flex;gap:1rem;justify-content:space-between;font-size:.92rem}\
.page-nav a{text-decoration:none}\
.page-nav a:hover{text-decoration:underline}\
.nav-index{margin:0 auto}\
.toc-list{list-style:none;padding:0}\
.toc-list li{margin:0 0 1rem}\
.toc-blurb{margin:.2rem 0 0;font-size:.92rem;color:#555}\
@media(prefers-color-scheme:dark){.toc-blurb{color:#a8a5a0}}\
@media print{.site-header,.page-nav{display:none}}";

/// Escape the four characters that matter in HTML text/attribute context.
pub(crate) fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
