//! The privacy a merge target takes on, so no source's text becomes more visible by moving into
//! it: the target gets the strictest `hidden` / `exclude_from_search` / `exclude_from_publish`
//! flags and lifecycle lock of itself and every source, counting flags a source gets from its
//! categories (tagged, or the section its prior chain sits in, for publish).
//!
//! Category-derived flags are folded into the target's own note-level flags rather than relying
//! on the copied category tags: removing a tag later must not release a hidden source's text.
//! Each flag the target did not already carry yields a [`MergePrivacyWarning`] for the preview.

use std::collections::{BTreeSet, HashSet};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::app::lifecycle::put_lock_in_force;
use crate::app::search::unreadable_category_names_from_last_scan;
use crate::error::CoreResult;
use crate::model::metadata::LockMode;
use crate::model::{Category, Note, PriorRef};
use crate::publish::withheld::compute_publish_withheld_set;
use crate::search::CategoryPrivacyFlags;
use crate::storage::{Book, NoteStore};

/// A protection the merge target inherits from a source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum MergeInheritedProtection {
    Hidden,
    ExcludeFromSearch,
    ExcludeFromPublish,
    Lock,
}

/// One protection the target gains from one source. A flag that several sources carry gives one
/// warning per source, so the preview can name all of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct MergePrivacyWarning {
    pub protection: MergeInheritedProtection,
    pub source_note_id: String,
    pub source_title: String,
    /// The category the flag comes from; `None` when it is the source note's own flag or lock.
    pub via_category: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct MergedPrivacyFlags {
    pub hidden: bool,
    pub exclude_from_search: bool,
    pub exclude_from_publish: bool,
}

/// The target's privacy after the merge, plus a warning per newly inherited protection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct MergedPrivacy {
    pub flags: MergedPrivacyFlags,
    pub lock: LockMode,
    pub warnings: Vec<MergePrivacyWarning>,
}

impl MergedPrivacy {
    /// Raise `target` to these flags and this lock. Never lowers anything the target had.
    pub fn apply_to(&self, target: &mut Note, now: DateTime<Utc>) {
        let lifecycle = &mut target.metadata.lifecycle;
        lifecycle.hidden |= self.flags.hidden;
        lifecycle.exclude_from_search |= self.flags.exclude_from_search;
        lifecycle.exclude_from_publish |= self.flags.exclude_from_publish;
        if self.lock.protection_rank() > lifecycle.lock.protection_rank() {
            // Raising also clears any pending downgrade: it targets a mode below the new lock.
            put_lock_in_force(lifecycle, self.lock, now);
        }
        // A pending downgrade below the inherited lock would later strip the protection the
        // source's text arrived with, so it is dropped (the user can request it again).
        if lifecycle.unlock_requested_at.is_some()
            && lifecycle.unlock_request_target.protection_rank() < self.lock.protection_rank()
        {
            lifecycle.unlock_requested_at = None;
            lifecycle.unlock_request_target = LockMode::None;
        }
    }
}

/// Compute the strictest privacy of `target` and `sources`. Sources must already be
/// de-duplicated and exclude the target.
pub fn strictest_privacy_for_merge(
    book: &Book,
    target: &Note,
    sources: &[Note],
) -> CoreResult<MergedPrivacy> {
    let category_privacy = CategoryDerivedPrivacy::load(book)?;
    let target_lifecycle = &target.metadata.lifecycle;
    let mut flags = MergedPrivacyFlags {
        hidden: target_lifecycle.hidden,
        exclude_from_search: target_lifecycle.exclude_from_search,
        exclude_from_publish: target_lifecycle.exclude_from_publish,
    };
    let mut lock = target_lifecycle.lock;
    let mut warnings = Vec::new();
    for source in sources {
        let source_section = section_category_of(book, source)?;
        let inherited = [
            (
                MergeInheritedProtection::Hidden,
                target_lifecycle.hidden,
                category_privacy.hidden_cause(source),
                &mut flags.hidden,
            ),
            (
                MergeInheritedProtection::ExcludeFromSearch,
                target_lifecycle.exclude_from_search,
                category_privacy.search_exclusion_cause(source),
                &mut flags.exclude_from_search,
            ),
            (
                MergeInheritedProtection::ExcludeFromPublish,
                target_lifecycle.exclude_from_publish,
                category_privacy.publish_exclusion_cause(source, source_section.as_deref()),
                &mut flags.exclude_from_publish,
            ),
        ];
        for (protection, target_already_had_it, cause, merged_flag) in inherited {
            let Some(via_category) = cause else {
                continue;
            };
            *merged_flag = true;
            if !target_already_had_it {
                warnings.push(warning(protection, source, via_category));
            }
        }

        let source_lock = source.metadata.lifecycle.lock;
        if source_lock.protection_rank() > lock.protection_rank() {
            lock = source_lock;
        }
        if source_lock.protection_rank() > target_lifecycle.lock.protection_rank() {
            warnings.push(warning(MergeInheritedProtection::Lock, source, None));
        }
    }
    Ok(MergedPrivacy {
        flags,
        lock,
        warnings,
    })
}

fn warning(
    protection: MergeInheritedProtection,
    source: &Note,
    via_category: Option<String>,
) -> MergePrivacyWarning {
    let what = match protection {
        MergeInheritedProtection::Hidden => "hidden",
        MergeInheritedProtection::ExcludeFromSearch => "excluded from search",
        MergeInheritedProtection::ExcludeFromPublish => "excluded from publish",
        MergeInheritedProtection::Lock => "locked",
    };
    let because = match &via_category {
        Some(category) => format!("'{}' is in category '{category}'", source.title),
        None => format!("'{}' is", source.title),
    };
    MergePrivacyWarning {
        protection,
        source_note_id: source.id.as_str().to_string(),
        source_title: source.title.clone(),
        message: format!("The merged note will be {what}, because {because} {what}."),
        via_category,
    }
}

/// Category privacy resolved once per merge.
struct CategoryDerivedPrivacy {
    /// Note-hiding (`hide_tagged_notes`) / search-excluded category names, unreadable files
    /// failing closed. The category-only `hidden` never makes a merged note hidden.
    tagged_flags: CategoryPrivacyFlags,
    /// Category names (with descendants) withheld from publish.
    publish_withheld_names: BTreeSet<String>,
    /// `hides_notes_tagged(name)` is true exactly when `name` or an ancestor has an unreadable
    /// file: built with every readable flag cleared, so only unreadability marks a name.
    unknown_flag_names: CategoryPrivacyFlags,
}

/// Where a cause is `Some(None)` the source's own flag applies, `Some(Some(name))` a category's.
type FlagCause = Option<Option<String>>;

impl CategoryDerivedPrivacy {
    fn load(book: &Book) -> CoreResult<Self> {
        let categories = book.store.categories()?;
        let unreadable = unreadable_category_names_from_last_scan(book);
        let categories_with_flags_cleared: Vec<Category> = categories
            .iter()
            .cloned()
            .map(|mut category| {
                category.hidden = false;
                category.hide_tagged_notes = false;
                category.exclude_from_search = false;
                category.exclude_from_publish = false;
                category
            })
            .collect();
        Ok(Self {
            tagged_flags: CategoryPrivacyFlags::from_categories_and_unreadable_names(
                &categories,
                &unreadable,
            ),
            publish_withheld_names: compute_publish_withheld_set(&[], &categories).category_names,
            unknown_flag_names: CategoryPrivacyFlags::from_categories_and_unreadable_names(
                &categories_with_flags_cleared,
                &unreadable,
            ),
        })
    }

    fn hidden_cause(&self, source: &Note) -> FlagCause {
        own_or_tagged(source.metadata.lifecycle.hidden, source, |name| {
            self.tagged_flags.hides_notes_tagged(name)
        })
    }

    fn search_exclusion_cause(&self, source: &Note) -> FlagCause {
        own_or_tagged(
            source.metadata.lifecycle.exclude_from_search,
            source,
            |name| self.tagged_flags.excludes_notes_tagged_from_search(name),
        )
    }

    /// Mirrors the publish rule (`publish::withheld`): the note's own flag, a withheld tagged
    /// category, or a withheld section. A category with unknown flags (unreadable file) fails
    /// closed, as it does for search.
    fn publish_exclusion_cause(&self, source: &Note, section: Option<&str>) -> FlagCause {
        let withholds = |name: &str| {
            self.publish_withheld_names.contains(name)
                || self.unknown_flag_names.hides_notes_tagged(name)
        };
        own_or_tagged(
            source.metadata.lifecycle.exclude_from_publish,
            source,
            withholds,
        )
        .or_else(|| {
            section
                .filter(|name| withholds(name))
                .map(|name| Some(name.to_string()))
        })
    }
}

fn own_or_tagged(own_flag: bool, source: &Note, is_flagged: impl Fn(&str) -> bool) -> FlagCause {
    if own_flag {
        return Some(None);
    }
    source
        .categories
        .iter()
        .find(|name| is_flagged(name))
        .map(|name| Some(name.clone()))
}

/// The category whose section `note` sits in: follow prior edges through notes to a category.
/// `None` for unsorted notes, chains ending at a missing note, and cycles (the same answers as
/// the publish withheld set). A note that exists but cannot be read is an error, not a gap: its
/// prior is unknown, so the source's section cannot be ruled out.
fn section_category_of(book: &Book, note: &Note) -> CoreResult<Option<String>> {
    let mut visited: HashSet<String> = HashSet::from([note.id.ulid().to_string()]);
    let mut prior = note.prior.clone();
    loop {
        match prior.map(|edge| edge.target) {
            None => return Ok(None),
            Some(PriorRef::Category(name)) => return Ok(Some(name)),
            Some(PriorRef::Note(parent_id)) => {
                if !visited.insert(parent_id.ulid().to_string()) {
                    return Ok(None);
                }
                match book.store.read_note_if_exists(&parent_id)? {
                    None => return Ok(None),
                    Some(parent) => prior = parent.prior,
                }
            }
        }
    }
}
