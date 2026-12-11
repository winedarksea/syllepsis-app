//! Application command surface for publishing & serving (platform-infra.md): export the book as a
//! multi-page (or single-page) static site and keep private content out of a GitHub publish.
//!
//! Both operations enforce the publish-exclusion capability (privacy-security.md): a note flagged
//! `exclude_from_publish` **or** a note in a category flagged `exclude_from_publish` is withheld
//! from the published site (transitively: subcategories and section contents of an excluded
//! category too, see [`publish_withheld_set`]), and the same set is written into the managed `.gitignore` block so a
//! `git push`-style publish never carries it. (The `private` preset turns this capability on along
//! with hiding and search-exclusion, but each is independently controllable.) Being merely `hidden`
//! from the local UI does not withhold a note from the publish. The full Google Drive backup is
//! unaffected — this is specifically about the *public* release surface.
//!
//! Page layout is driven by `book.config.publish.page_mode` ([`PageMode`]): `single` renders
//! everything onto one `index.html` (today's layout, plus working internal links); `per_chapter`
//! (the default) writes one page per top-level category with an index/TOC page; `per_note` writes
//! one page per note. Every mode shares the same [`site::render_page`] shell, the same internal
//! link resolution ([`links::LinkMap`]), and the same manifest-based stale-file cleanup so
//! switching modes on an existing publish folder never leaves orphaned pages behind.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use chrono::{DateTime, Utc};
use pulldown_cmark::Options;
use serde::{Deserialize, Serialize};

use crate::app::lifecycle::NoteRef;
use crate::app::merge_redirects::merge_redirect_aliases;
use crate::config::PageMode;
use crate::error::CoreResult;
use crate::id;
use crate::model::{Category, Note, ObjectType};
use crate::publish::links::LinkMap;
use crate::publish::{self, feed, links, site};
use crate::sort::{self, ChapterRender, RenderItem, SplitRender};
use crate::storage::{Book, NoteStore};

#[path = "publish_page_modes.rs"]
mod page_modes;
use page_modes::{render_per_chapter, render_per_note, render_single, SiteIdentity};

#[path = "publish_assets.rs"]
mod assets;
pub(crate) use assets::{inline_asset_data_uri, show_object_assets_inline};

// The git half of publish exclusion lives with the git commands; re-exported here because the
// static-site publish and the `.gitignore` block share one withheld set.
pub use crate::app::git::privacy::{
    refresh_private_gitignore, refresh_private_gitignore_if_git_book, GitignoreReport,
};

/// Outcome of a static-site publish.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct PublishReport {
    /// Absolute path of the written `index.html`.
    pub index_path: String,
    /// Notes included in the published manuscript.
    pub published_notes: usize,
    /// Notes withheld because they (or their category) are excluded from publish.
    pub excluded_private: usize,
    /// Every page written, `out_dir`-relative (e.g. `index.html`, `chapters/kitchen.html`).
    pub pages_written: Vec<String>,
    /// Notes withheld from this publish, for display (id + title).
    pub withheld_notes: Vec<NoteRef>,
    /// Stale pages from a previous publish (different mode, renamed/removed chapter, ...) that
    /// were removed because a manifest from a prior run was found. `out_dir`-relative.
    pub stale_removed: Vec<String>,
    /// `assets/...` paths a published note references that are missing or unreadable (absent,
    /// not a regular file, outside the book's `assets/` folder, or failing to copy), so they
    /// were not copied and will not display on the site.
    #[serde(default)]
    pub missing_assets: Vec<String>,
}

/// Facts about a published note snapshotted before it's consumed into the render tree (which
/// drops the title and keeps only what the book view needs).
struct NoteFacts {
    title: String,
    updated: DateTime<Utc>,
    summary: String,
    body: String,
}

impl NoteFacts {
    /// `summary` if non-empty, else a plain-text excerpt of the body.
    fn description(&self) -> String {
        if !self.summary.trim().is_empty() {
            self.summary.clone()
        } else {
            site::plain_text_excerpt(&self.body, 160)
        }
    }
}

/// The manifest of files a prior publish wrote, so a later publish (possibly a different mode)
/// can remove exactly what it no longer writes and nothing else.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Manifest {
    version: u32,
    files: Vec<String>,
}

const MANIFEST_FILE: &str = ".syllepsis-publish.json";

/// Render the book's **public** view (publish-excluded notes and notes in publish-excluded
/// categories removed) to `out_dir`, in whatever page mode `book.config.publish.page_mode`
/// selects. Returns what was published, what was withheld, and every page written.
/// `render_code_block(language, code) -> Option<html>` is called for each fenced code block; pass
/// `&|_, _| None` for a plain export with no plugin rendering.
pub fn publish_site(
    book: &Book,
    out_dir: &Path,
    render_code_block: &dyn Fn(&str, &str) -> Option<String>,
) -> CoreResult<PublishReport> {
    let all_notes = book.store.read_all_notes()?;
    let all_categories = categories_refusing_unreadable_files(book, "publish")?;
    // Links to a merged (trashed or purged) source follow it to its merge target's page, when
    // that target is itself published.
    let mut link_map = LinkMap::new();
    for (alias_ulid, target_ulid) in merge_redirect_aliases(book, &all_notes)? {
        link_map.insert_alias(alias_ulid, target_ulid);
    }
    // Transitive: descendants of an excluded category and notes positioned inside its section are
    // withheld too (publish::withheld). Shared with the git exclusion so both agree.
    let withheld_set = publish::withheld::compute_publish_withheld_set(&all_notes, &all_categories);

    // The "active" corpus a publish considers: everything except archived and pending-deletion
    // notes. Each active note is then either published or withheld for publish-exclusion, so the two
    // partition it exactly. A merely-`hidden` note still publishes — hiding from the local UI is
    // independent from public release. Every note not published (withheld, archived, trashed,
    // commentary) is a gap that its successors are bridged over, so they keep their place.
    let (active, mut removed): (Vec<Note>, Vec<Note>) = all_notes.into_iter().partition(|n| {
        n.object_type != ObjectType::Commentary
            && !n.metadata.lifecycle.archived
            && n.metadata.lifecycle.marked_for_deletion_at.is_none()
    });
    let active_count = active.len();

    let (mut public, withheld): (Vec<Note>, Vec<Note>) = active
        .into_iter()
        .partition(|n| !withheld_set.withholds_note(n));
    let published_notes = public.len();
    let withheld_notes: Vec<NoteRef> = withheld
        .iter()
        .map(|n| NoteRef {
            id: n.id.to_string(),
            title: n.title.clone(),
        })
        .collect();
    removed.extend(withheld);
    sort::bridge_priors_over_removed_notes(&mut public, &removed);
    assets::show_object_assets_inline(&book.root, &mut public)?;

    let categories: Vec<Category> = all_categories
        .into_iter()
        .filter(|c| !withheld_set.withholds_category(&c.name))
        .collect();

    let facts: HashMap<String, NoteFacts> = public
        .iter()
        .map(|n| {
            (
                n.id.as_str().to_string(),
                NoteFacts {
                    title: n.title.clone(),
                    updated: n.metadata.dates.updated,
                    summary: n.summary.clone(),
                    body: n.body.clone(),
                },
            )
        })
        .collect();

    let publish_cfg = book.config.publish.clone();
    let site = SiteIdentity {
        site_title: publish_cfg
            .site_title
            .clone()
            .unwrap_or_else(|| book.metadata.name.clone()),
        lang: book.metadata.language.clone(),
        icon_href: crate::app::book_cover::displayable_book_cover(&book.metadata)
            .map(crate::publish::favicon::emoji_favicon_href),
    };

    let split = sort::render_split(public, categories, &book.config.book_render);

    std::fs::create_dir_all(out_dir)?;

    let outcome = match publish_cfg.page_mode {
        PageMode::Single => render_single(
            &split,
            &facts,
            &site,
            &publish_cfg,
            render_code_block,
            link_map,
        ),
        PageMode::PerChapter => render_per_chapter(
            &split,
            &facts,
            &site,
            &publish_cfg,
            render_code_block,
            link_map,
        ),
        PageMode::PerNote => render_per_note(
            &split,
            &facts,
            &site,
            &publish_cfg,
            render_code_block,
            link_map,
        ),
    };

    for (rel_path, contents) in &outcome.pages {
        let full = out_dir.join(rel_path);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&full, contents)?;
    }

    if let Some(base_url) = &publish_cfg.base_url {
        let sitemap = feed::render_sitemap(base_url, &outcome.sitemap_entries());
        std::fs::write(out_dir.join("sitemap.xml"), sitemap)?;
        let atom = feed::render_atom_feed(
            base_url,
            &site.site_title,
            Utc::now(),
            outcome.feed_entries(),
        );
        std::fs::write(out_dir.join("feed.xml"), atom)?;
    }
    let robots = feed::render_robots_txt(publish_cfg.base_url.as_deref());
    std::fs::write(out_dir.join("robots.txt"), robots)?;

    let published_assets = assets::copy_published_assets(&book.root, out_dir, &split)?;

    let mut all_files: Vec<String> = outcome.pages.iter().map(|(p, _)| p.clone()).collect();
    all_files.extend(published_assets.copied);
    all_files.push("robots.txt".to_string());
    if publish_cfg.base_url.is_some() {
        all_files.push("sitemap.xml".to_string());
        all_files.push("feed.xml".to_string());
    }
    all_files.sort();

    let stale_removed = cleanup_stale_files(out_dir, &book.root, &all_files)?;

    let index_path = out_dir.join("index.html");

    Ok(PublishReport {
        index_path: index_path.to_string_lossy().into_owned(),
        published_notes,
        excluded_private: active_count.saturating_sub(published_notes),
        pages_written: all_files,
        withheld_notes,
        stale_removed,
        missing_assets: published_assets.missing,
    })
}

/// Everything a page-mode renderer produces: the pages to write plus what the feed/sitemap need.
struct RenderOutcome {
    /// `(out_dir-relative path, file contents)`, in write order.
    pages: Vec<(String, String)>,
    /// One entry per chapter: `(title, href, most-recently-updated note in it)`.
    chapters: Vec<(String, String, DateTime<Utc>)>,
}

impl RenderOutcome {
    fn feed_entries(&self) -> Vec<feed::ChapterFeedEntry<'_>> {
        self.chapters
            .iter()
            .map(|(title, href, updated)| feed::ChapterFeedEntry {
                title,
                href,
                updated: *updated,
            })
            .collect()
    }

    fn sitemap_entries(&self) -> Vec<feed::SitemapEntry<'_>> {
        let book_updated = self
            .chapters
            .iter()
            .map(|(_, _, u)| *u)
            .max()
            .unwrap_or_else(Utc::now);
        self.pages
            .iter()
            .map(|(href, _)| {
                // A chapter/note page's own lastmod if we tracked one for it, else the whole
                // book's most-recently-updated note (a reasonable stand-in for TOC/index pages).
                let lastmod = self
                    .chapters
                    .iter()
                    .find(|(_, chapter_href, _)| chapter_href == href)
                    .map(|(_, _, u)| *u)
                    .unwrap_or(book_updated);
                feed::SitemapEntry {
                    href,
                    last_modified: lastmod,
                }
            })
            .collect()
    }
}

/// `cat-<slugified-category-name>` — a stable, collision-free heading anchor for a chapter's
/// section on a shared page (single/per_note index), independent of the auto-assigned heading ids
/// (which dedupe against arbitrary in-body headings and so can't be predicted ahead of render).
fn chapter_anchor(category_name: &str) -> String {
    format!("cat-{}", id::slugify(category_name))
}

/// Markdown for one chapter, with a manual anchor span ahead of its heading (for feed/TOC targets)
/// and per-note anchors within (for internal note links), matching [`sort::to_markdown_anchored`].
fn chapter_markdown(chapter: &ChapterRender) -> String {
    format!(
        "<span id=\"{}\"></span>\n\n{}",
        chapter_anchor(&chapter.category),
        sort::to_markdown_anchored(&chapter.items)
    )
}

fn chapter_description(
    chapter: &ChapterRender,
    facts: &HashMap<String, NoteFacts>,
) -> Option<String> {
    chapter.items.iter().find_map(|item| match item {
        RenderItem::Note(n) => facts.get(n.id.as_str()).map(NoteFacts::description),
        _ => None,
    })
}

fn chapter_updated(chapter: &ChapterRender, facts: &HashMap<String, NoteFacts>) -> DateTime<Utc> {
    chapter
        .items
        .iter()
        .filter_map(|item| match item {
            RenderItem::Note(n) => facts.get(n.id.as_str()).map(|f| f.updated),
            _ => None,
        })
        .max()
        .unwrap_or_else(Utc::now)
}

/// Assign each chapter a unique, filesystem-safe filename: slugified category name, falling back
/// to `chapter-<n>` when the slug is empty, with a `-2`, `-3`, ... suffix on collision.
fn chapter_filenames(chapters: &[ChapterRender]) -> Vec<String> {
    let mut used: HashSet<String> = HashSet::new();
    chapters
        .iter()
        .enumerate()
        .map(|(idx, chapter)| {
            let slug = id::slugify(&chapter.category);
            let base = if slug.is_empty() {
                format!("chapter-{}", idx + 1)
            } else {
                slug
            };
            let mut candidate = base.clone();
            let mut n = 2;
            while used.contains(&candidate) {
                candidate = format!("{base}-{n}");
                n += 1;
            }
            used.insert(candidate.clone());
            candidate
        })
        .collect()
}

// ── manifest-based stale-file cleanup ────────────────────────────────────────────────

/// Remove files a prior publish wrote that the current one no longer writes, then persist the new
/// manifest. Never touches a path outside `out_dir` (rejects `..` or absolute entries) and never
/// deletes anything when no manifest exists yet. When `out_dir` is (or links to) the book folder,
/// an `assets/` entry that resolves to the book's own asset is kept: it is the user's image, not
/// a publish output.
fn cleanup_stale_files(
    out_dir: &Path,
    book_root: &Path,
    new_files: &[String],
) -> CoreResult<Vec<String>> {
    let manifest_path = out_dir.join(MANIFEST_FILE);
    let mut removed = Vec::new();

    if let Ok(contents) = std::fs::read_to_string(&manifest_path) {
        if let Ok(previous) = serde_json::from_str::<Manifest>(&contents) {
            let keep: HashSet<&String> = new_files.iter().collect();
            for old in &previous.files {
                if old.contains("..") || Path::new(old).is_absolute() {
                    continue;
                }
                if keep.contains(old) {
                    continue;
                }
                let full = out_dir.join(old);
                if old.starts_with("assets/")
                    && assets::is_same_existing_file(&full, &book_root.join(old))
                {
                    continue;
                }
                if full.is_file() {
                    std::fs::remove_file(&full)?;
                    removed.push(old.clone());
                }
            }
            for dir_name in ["chapters", "notes", "assets"] {
                let dir = out_dir.join(dir_name);
                if dir.is_dir() {
                    let empty = std::fs::read_dir(&dir)?.next().is_none();
                    if empty {
                        std::fs::remove_dir(&dir)?;
                    }
                }
            }
        }
    }

    let manifest = Manifest {
        version: 1,
        files: new_files.to_vec(),
    };
    std::fs::write(&manifest_path, serde_json::to_string_pretty(&manifest)?)?;
    Ok(removed)
}

/// The notes and categories a publish withholds (and a git publish must exclude), computed
/// transitively over category parents and section containment; see [`publish::withheld`].
pub fn publish_withheld_set(
    book: &Book,
    operation: &str,
) -> CoreResult<publish::withheld::PublishWithheldSet> {
    Ok(publish::withheld::compute_publish_withheld_set(
        &book.store.read_all_notes()?,
        &categories_refusing_unreadable_files(book, operation)?,
    ))
}

/// Every category, or an error while any category file is unreadable. An unreadable category's
/// privacy flags are unknown, and they govern its notes and child categories, so a privacy
/// decision (site publish, git exclusion) must not be made without them; nothing is inferred.
/// `operation` is the verb phrase the refusal names ("refusing to {operation}"), so a pull is
/// not reported as a publish. It only changes the wording, never whether the refusal happens.
pub(crate) fn categories_refusing_unreadable_files(
    book: &Book,
    operation: &str,
) -> CoreResult<Vec<crate::model::Category>> {
    let categories = book.store.categories()?;
    let unreadable_paths = book.store.category_scan_issue_paths();
    if !unreadable_paths.is_empty() {
        return Err(crate::error::CoreError::InvalidBook(format!(
            "refusing to {operation} while category file(s) cannot be read, because their privacy \
             settings decide which notes are private. Fix or remove: {}",
            unreadable_paths.join(", ")
        )));
    }
    Ok(categories)
}

#[cfg(test)]
#[path = "publish_tests_privacy.rs"]
mod tests_privacy;

#[cfg(test)]
#[path = "publish_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "publish_tests_assets.rs"]
mod tests_assets;

#[cfg(test)]
#[path = "publish_tests_object_assets.rs"]
mod tests_object_assets;
