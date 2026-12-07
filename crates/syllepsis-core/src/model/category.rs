//! Categories serve two purposes (core-concepts.md): linking notes to a topic (as a
//! hashtag) and acting as chapters/sections in book view.
//!
//! Categories live in the book's `_categories/` folder as small frontmatter files. They form
//! their own hierarchy via [`Category::parent`]; **a category's parent is always another
//! category, never a note**.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::model::world::SpatialRegion;

/// Default visual heading weight when a category does not specify one.
const DEFAULT_HEADING_LEVEL: u8 = 2;

// No `Eq`: a `region` may carry `f64` normalized coordinates (`SpatialRegion`), which are not `Eq`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct Category {
    /// No-whitespace name used as a hashtag (e.g. `electrical` → `#electrical`). Canonical key.
    pub name: String,
    /// Display heading (may contain whitespace), e.g. "Electrical Systems".
    #[serde(default)]
    pub long_name: String,
    /// Visual heading weight H1–H6+. **Stylistic only** — it does not set hierarchy position,
    /// except as a tiebreaker between siblings sharing a parent (see `sort`).
    #[serde(default = "default_heading_level")]
    pub heading_level: u8,
    /// Optional icon (like a book cover) for visual distinction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Parent category name; `None` for a top-level category.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// Optional spatial location token (e.g. the `#kitchen` pin on a floorplan). Stored as the
    /// raw `loc:` token; its world prefix anchors the category in a [world](SpatialRegion) and the
    /// coordinate is its pin/anchor. Resolution is in [`crate::spatial`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    /// Optional clickable **area** in the same world as [`Self::location`]. When set, the category
    /// renders as a region (a room on a floorplan) rather than a single pin; clicking it runs the
    /// filtered-sorted view for this category. `location` still supplies the world + anchor point.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<SpatialRegion>,
    /// The category itself is hidden: left out of category lists (sidebar), search facets and the
    /// REST/MCP API's category names. Its notes are unaffected; [`Self::hide_tagged_notes`] hides
    /// them. (Before the split this flag also hid notes; stored `hidden: true` keeps only the
    /// category-level meaning, deliberately without migration.)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// Notes tagged with this category (or a subcategory) are hidden from default views, exports,
    /// the graph, pack export and the API, exactly like a note-level `hidden`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_tagged_notes: bool,
    /// Notes in this category are excluded from search + RAG retrieval.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exclude_from_search: bool,
    /// This category file and its notes are added to `.gitignore` and excluded from the publish.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exclude_from_publish: bool,
    /// Deserialize-only capture of the legacy single `private` flag. Never written back
    /// (`skip_serializing`); [`Self::normalize`] fans it out to the four flags above at load.
    #[serde(default, skip_serializing, rename = "private")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
    legacy_private: bool,
    /// Category-file keys this build does not know (written by a newer build, a sync peer, or the
    /// user in another editor). Captured on parse and written back verbatim so a save never drops
    /// them; `BTreeMap` keeps their output order stable across rewrites.
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
    pub extra: BTreeMap<String, serde_yaml::Value>,
    /// Markdown the user wrote below the category frontmatter (a chapter intro, notes). Not a YAML
    /// key and not sent over the API: `store::parse_category` attaches it, `serialize_category`
    /// writes it back, and API overwrites carry the stored one over (like `extra`).
    #[serde(skip)]
    pub body: String,
}

fn default_heading_level() -> u8 {
    DEFAULT_HEADING_LEVEL
}

impl Category {
    /// Create a category from a hashtag name, defaulting the display name to the same value.
    pub fn new(name: impl Into<String>) -> Category {
        let name = name.into();
        Category {
            long_name: name.clone(),
            name,
            heading_level: DEFAULT_HEADING_LEVEL,
            icon: None,
            parent: None,
            location: None,
            region: None,
            hidden: false,
            hide_tagged_notes: false,
            exclude_from_search: false,
            exclude_from_publish: false,
            legacy_private: false,
            extra: BTreeMap::new(),
            body: String::new(),
        }
    }

    /// The heading text shown in book view (falls back to the hashtag name if unset).
    pub fn heading_text(&self) -> &str {
        if self.long_name.is_empty() {
            &self.name
        } else {
            &self.long_name
        }
    }

    /// Migrate a legacy `private: true` category to the independent capability flags. Legacy
    /// `private` hid the category's notes, so it maps to `hide_tagged_notes` as well. Called
    /// at the category load boundary (`store::parse_category`) so the legacy key is never written
    /// back. Mirrors [`crate::model::metadata::Lifecycle::normalize`].
    pub fn normalize(&mut self) {
        if self.legacy_private {
            self.hidden = true;
            self.hide_tagged_notes = true;
            self.exclude_from_search = true;
            self.exclude_from_publish = true;
            self.legacy_private = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_heading_fallback() {
        let mut c = Category::new("electrical");
        assert_eq!(c.heading_level, DEFAULT_HEADING_LEVEL);
        assert_eq!(c.heading_text(), "electrical");
        c.long_name = "Electrical Systems".into();
        assert_eq!(c.heading_text(), "Electrical Systems");
    }

    #[test]
    fn round_trips() {
        let c = Category::new("kitchen");
        let yaml = serde_yaml::to_string(&c).unwrap();
        let back: Category = serde_yaml::from_str(&yaml).unwrap();
        assert_eq!(c, back);
    }

    #[test]
    fn legacy_private_category_migrates_to_every_capability() {
        let mut c: Category = serde_yaml::from_str(
            "name: secret\nlong_name: Secret\nheading_level: 2\nprivate: true",
        )
        .unwrap();
        assert!(!c.hidden && !c.exclude_from_search && !c.exclude_from_publish);

        c.normalize();
        assert!(c.hidden && c.hide_tagged_notes && c.exclude_from_search && c.exclude_from_publish);

        let yaml = serde_yaml::to_string(&c).unwrap();
        assert!(yaml.contains("hidden: true"));
        assert!(yaml.contains("hide_tagged_notes: true"));
        assert!(yaml.contains("exclude_from_search: true"));
        assert!(yaml.contains("exclude_from_publish: true"));
        assert!(!yaml.contains("private"));
    }

    #[test]
    fn stored_hidden_flag_keeps_category_only_meaning() {
        let c: Category =
            serde_yaml::from_str("name: diary\nlong_name: Diary\nhidden: true").unwrap();
        assert!(c.hidden);
        assert!(
            !c.hide_tagged_notes,
            "no migration: old hidden must not start hiding notes"
        );
        let yaml = serde_yaml::to_string(&c).unwrap();
        assert!(
            !yaml.contains("hide_tagged_notes"),
            "a false flag is not written: {yaml}"
        );
    }
}
