//! The three publish page layouts ([`PageMode`]): one page, one page per chapter, or one page
//! per note. Each returns a [`RenderOutcome`]; writing files and cleanup stay in the parent.
//! Each takes a [`LinkMap`] already holding the merge aliases and adds its published notes.

use super::*;

/// What every page of the site shares: its title, language, and favicon.
pub(super) struct SiteIdentity {
    pub(super) site_title: String,
    pub(super) lang: String,
    /// The book cover emoji favicon (`publish::favicon`), `None` when no cover is set.
    pub(super) icon_href: Option<String>,
}

// ── single mode ──────────────────────────────────────────────────────────────────────

pub(super) fn render_single(
    split: &SplitRender,
    facts: &HashMap<String, NoteFacts>,
    site: &SiteIdentity,
    cfg: &crate::config::PublishConfig,
    render_code_block: &dyn Fn(&str, &str) -> Option<String>,
    mut link_map: LinkMap,
) -> RenderOutcome {
    let SiteIdentity {
        site_title,
        lang,
        icon_href,
    } = site;
    for chapter in &split.chapters {
        for item in &chapter.items {
            if let RenderItem::Note(n) = item {
                link_map.insert(n.id.ulid().to_string(), "index.html", n.id.as_str());
            }
        }
    }
    for item in &split.loose {
        if let RenderItem::Note(n) = item {
            link_map.insert(n.id.ulid().to_string(), "index.html", n.id.as_str());
        }
    }

    let mut markdown = String::new();
    for chapter in &split.chapters {
        markdown.push_str(&chapter_markdown(chapter));
        markdown.push_str("\n\n");
    }
    markdown.push_str(&sort::to_markdown_anchored(&split.loose));

    let ctx = publish::LinkRewriteContext {
        link_map: &link_map,
        current_page: "index.html",
        mode: PageMode::Single,
    };
    let mut body_html = String::new();
    publish::push_html_for_publish(
        &mut body_html,
        &markdown,
        Options::all(),
        render_code_block,
        Some(&ctx),
    );

    let canonical_url = cfg.base_url.as_ref().map(|b| format!("{b}/index.html"));
    let meta = site::PageMeta {
        page_title: site_title,
        site_title,
        lang,
        description: cfg.description.as_deref(),
        author: cfg.author.as_deref(),
        is_index: true,
        canonical_url,
        feed_href: cfg.base_url.as_ref().map(|_| "feed.xml"),
        index_href: None,
        prev: None,
        next: None,
        icon_href: icon_href.clone(),
    };
    let html = site::render_page(&meta, &body_html);

    let chapters = split
        .chapters
        .iter()
        .map(|c| {
            (
                c.heading_text.clone(),
                format!("index.html#{}", chapter_anchor(&c.category)),
                chapter_updated(c, facts),
            )
        })
        .collect();

    RenderOutcome {
        pages: vec![("index.html".to_string(), html)],
        chapters,
    }
}

// ── per_chapter mode ─────────────────────────────────────────────────────────────────

pub(super) fn render_per_chapter(
    split: &SplitRender,
    facts: &HashMap<String, NoteFacts>,
    site: &SiteIdentity,
    cfg: &crate::config::PublishConfig,
    render_code_block: &dyn Fn(&str, &str) -> Option<String>,
    mut link_map: LinkMap,
) -> RenderOutcome {
    let SiteIdentity {
        site_title,
        lang,
        icon_href,
    } = site;
    let filenames = chapter_filenames(&split.chapters);
    let chapter_pages: Vec<String> = filenames
        .iter()
        .map(|f| format!("chapters/{f}.html"))
        .collect();

    for (chapter, page) in split.chapters.iter().zip(&chapter_pages) {
        for item in &chapter.items {
            if let RenderItem::Note(n) = item {
                link_map.insert(n.id.ulid().to_string(), page.clone(), n.id.as_str());
            }
        }
    }
    for item in &split.loose {
        if let RenderItem::Note(n) = item {
            link_map.insert(n.id.ulid().to_string(), "index.html", n.id.as_str());
        }
    }

    let mut pages = Vec::new();

    // Chapter pages, each with prev/next among chapters.
    for (idx, chapter) in split.chapters.iter().enumerate() {
        let page = &chapter_pages[idx];
        let markdown = sort::to_markdown_anchored(&chapter.items);
        let ctx = publish::LinkRewriteContext {
            link_map: &link_map,
            current_page: page,
            mode: PageMode::PerChapter,
        };
        let mut body_html = String::new();
        publish::push_html_for_publish(
            &mut body_html,
            &markdown,
            Options::all(),
            render_code_block,
            Some(&ctx),
        );

        let canonical_url = cfg.base_url.as_ref().map(|b| format!("{b}/{page}"));
        let description = chapter_description(chapter, facts);
        let meta = site::PageMeta {
            page_title: &chapter.heading_text,
            site_title,
            lang,
            description: description.as_deref(),
            author: cfg.author.as_deref(),
            is_index: false,
            canonical_url,
            feed_href: cfg.base_url.as_ref().map(|_| "../feed.xml"),
            index_href: Some("../index.html"),
            prev: (idx > 0).then(|| site::NavLink {
                href: format!("../{}", chapter_pages[idx - 1]),
                title: split.chapters[idx - 1].heading_text.clone(),
            }),
            next: (idx + 1 < split.chapters.len()).then(|| site::NavLink {
                href: format!("../{}", chapter_pages[idx + 1]),
                title: split.chapters[idx + 1].heading_text.clone(),
            }),
            icon_href: icon_href.clone(),
        };
        pages.push((page.clone(), site::render_page(&meta, &body_html)));
    }

    // Index/TOC page: chapter links + blurbs, then loose-note content underneath.
    let mut toc = String::from("<nav class=\"toc\"><ul class=\"toc-list\">\n");
    for (chapter, page) in split.chapters.iter().zip(&chapter_pages) {
        toc.push_str(&format!(
            "<li><a href=\"{}\">{}</a>",
            page,
            publish::escape_html(&chapter.heading_text)
        ));
        if let Some(desc) = chapter_description(chapter, facts) {
            toc.push_str(&format!(
                "<p class=\"toc-blurb\">{}</p>",
                publish::escape_html(&desc)
            ));
        }
        toc.push_str("</li>\n");
    }
    toc.push_str("</ul></nav>\n");

    let loose_markdown = sort::to_markdown_anchored(&split.loose);
    let ctx = publish::LinkRewriteContext {
        link_map: &link_map,
        current_page: "index.html",
        mode: PageMode::PerChapter,
    };
    let mut loose_html = String::new();
    publish::push_html_for_publish(
        &mut loose_html,
        &loose_markdown,
        Options::all(),
        render_code_block,
        Some(&ctx),
    );

    let index_body = format!("{toc}{loose_html}");
    let canonical_url = cfg.base_url.as_ref().map(|b| format!("{b}/index.html"));
    let meta = site::PageMeta {
        page_title: site_title,
        site_title,
        lang,
        description: cfg.description.as_deref(),
        author: cfg.author.as_deref(),
        is_index: true,
        canonical_url,
        feed_href: cfg.base_url.as_ref().map(|_| "feed.xml"),
        index_href: None,
        prev: None,
        next: None,
        icon_href: icon_href.clone(),
    };
    pages.insert(
        0,
        (
            "index.html".to_string(),
            site::render_page(&meta, &index_body),
        ),
    );

    let chapters = split
        .chapters
        .iter()
        .zip(&chapter_pages)
        .map(|(c, page)| {
            (
                c.heading_text.clone(),
                page.clone(),
                chapter_updated(c, facts),
            )
        })
        .collect();

    RenderOutcome { pages, chapters }
}

// ── per_note mode ────────────────────────────────────────────────────────────────────

pub(super) fn render_per_note(
    split: &SplitRender,
    facts: &HashMap<String, NoteFacts>,
    site: &SiteIdentity,
    cfg: &crate::config::PublishConfig,
    render_code_block: &dyn Fn(&str, &str) -> Option<String>,
    mut link_map: LinkMap,
) -> RenderOutcome {
    let SiteIdentity {
        site_title,
        lang,
        icon_href,
    } = site;
    // Linear note order: chapters' notes in document order, then loose notes.
    let mut note_ids: Vec<String> = Vec::new();
    for chapter in &split.chapters {
        for item in &chapter.items {
            if let RenderItem::Note(n) = item {
                note_ids.push(n.id.as_str().to_string());
            }
        }
    }
    for item in &split.loose {
        if let RenderItem::Note(n) = item {
            note_ids.push(n.id.as_str().to_string());
        }
    }

    let note_page = |id: &str| format!("notes/{id}.html");

    for id in &note_ids {
        link_map.insert(links::ulid_tail(id).to_string(), note_page(id), id.clone());
    }

    let mut pages = Vec::new();

    for item in split
        .chapters
        .iter()
        .flat_map(|c| c.items.iter())
        .chain(split.loose.iter())
    {
        let RenderItem::Note(n) = item else { continue };
        let id_str = n.id.as_str();
        let idx = note_ids.iter().position(|x| x == id_str).unwrap();
        let page = note_page(id_str);

        let markdown = sort::to_markdown_anchored(std::slice::from_ref(item));
        let ctx = publish::LinkRewriteContext {
            link_map: &link_map,
            current_page: &page,
            mode: PageMode::PerNote,
        };
        let mut body_html = String::new();
        publish::push_html_for_publish(
            &mut body_html,
            &markdown,
            Options::all(),
            render_code_block,
            Some(&ctx),
        );

        let title = facts
            .get(id_str)
            .map(|f| f.title.clone())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| "(untitled)".to_string());
        let description = facts.get(id_str).map(NoteFacts::description);
        let canonical_url = cfg.base_url.as_ref().map(|b| format!("{b}/{page}"));

        let meta = site::PageMeta {
            page_title: &title,
            site_title,
            lang,
            description: description.as_deref(),
            author: cfg.author.as_deref(),
            is_index: false,
            canonical_url,
            feed_href: cfg.base_url.as_ref().map(|_| "../feed.xml"),
            index_href: Some("../index.html"),
            prev: (idx > 0).then(|| {
                let prev_id = &note_ids[idx - 1];
                site::NavLink {
                    href: format!("../{}", note_page(prev_id)),
                    title: facts
                        .get(prev_id.as_str())
                        .map(|f| f.title.clone())
                        .filter(|t| !t.is_empty())
                        .unwrap_or_else(|| "(untitled)".to_string()),
                }
            }),
            next: (idx + 1 < note_ids.len()).then(|| {
                let next_id = &note_ids[idx + 1];
                site::NavLink {
                    href: format!("../{}", note_page(next_id)),
                    title: facts
                        .get(next_id.as_str())
                        .map(|f| f.title.clone())
                        .filter(|t| !t.is_empty())
                        .unwrap_or_else(|| "(untitled)".to_string()),
                }
            }),
            icon_href: icon_href.clone(),
        };
        pages.push((page, site::render_page(&meta, &body_html)));
    }

    // Index/TOC page: grouped by chapter heading, loose notes last.
    let mut toc = String::from("<nav class=\"toc\">\n");
    for chapter in &split.chapters {
        // The `cat-<slug>` id is what the feed/sitemap chapter entries point at
        // (`index.html#cat-<slug>`), so it must exist on the per_note index page too.
        toc.push_str(&format!(
            "<h2 id=\"{}\">{}</h2>\n<ul class=\"toc-list\">\n",
            chapter_anchor(&chapter.category),
            publish::escape_html(&chapter.heading_text)
        ));
        for item in &chapter.items {
            if let RenderItem::Note(n) = item {
                let id_str = n.id.as_str();
                let title = facts
                    .get(id_str)
                    .map(|f| f.title.clone())
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| "(untitled)".to_string());
                toc.push_str(&format!(
                    "<li><a href=\"{}\">{}</a></li>\n",
                    note_page(id_str),
                    publish::escape_html(&title)
                ));
            }
        }
        toc.push_str("</ul>\n");
    }
    if !split.loose.is_empty() {
        toc.push_str("<h2>Uncategorized</h2>\n<ul class=\"toc-list\">\n");
        for item in &split.loose {
            if let RenderItem::Note(n) = item {
                let id_str = n.id.as_str();
                let title = facts
                    .get(id_str)
                    .map(|f| f.title.clone())
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| "(untitled)".to_string());
                toc.push_str(&format!(
                    "<li><a href=\"{}\">{}</a></li>\n",
                    note_page(id_str),
                    publish::escape_html(&title)
                ));
            }
        }
        toc.push_str("</ul>\n");
    }
    toc.push_str("</nav>\n");

    let canonical_url = cfg.base_url.as_ref().map(|b| format!("{b}/index.html"));
    let meta = site::PageMeta {
        page_title: site_title,
        site_title,
        lang,
        description: cfg.description.as_deref(),
        author: cfg.author.as_deref(),
        is_index: true,
        canonical_url,
        feed_href: cfg.base_url.as_ref().map(|_| "feed.xml"),
        index_href: None,
        prev: None,
        next: None,
        icon_href: icon_href.clone(),
    };
    pages.insert(
        0,
        ("index.html".to_string(), site::render_page(&meta, &toc)),
    );

    let chapters = split
        .chapters
        .iter()
        .map(|c| {
            (
                c.heading_text.clone(),
                format!("index.html#{}", chapter_anchor(&c.category)),
                chapter_updated(c, facts),
            )
        })
        .collect();

    RenderOutcome { pages, chapters }
}
