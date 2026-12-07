//! Book-wide aggregate statistics.

use super::*;

/// Aggregate statistics about a book.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct BookStats {
    pub total_notes: usize,
    pub sorted_notes: usize,
    pub unsorted_notes: usize,
    pub hidden_notes: usize,
    pub archived_notes: usize,
    pub starred_notes: usize,
    pub notes_by_type: HashMap<String, usize>,
    pub notes_by_category: HashMap<String, usize>,
    pub total_categories: usize,
    pub notes_with_location: usize,
    pub avg_word_count: usize,
    pub notes_with_attachments: usize,
    pub ai_generated_notes: usize,
    pub uncategorized_notes: usize,
    pub created_this_week: usize,
    pub updated_this_week: usize,
    pub overdue_tasks: usize,
    pub core_priority_notes: usize,
    pub scheduled_for_deletion: usize,
}

/// Aggregate statistics about a book.
pub fn book_stats(book: &Book) -> CoreResult<BookStats> {
    let all_notes = book.store.read_all_notes()?;
    let categories = all_categories(book)?;
    let now = Utc::now();
    let week_ago = now - Duration::days(7);

    let mut stats = BookStats {
        total_notes: 0,
        sorted_notes: 0,
        unsorted_notes: 0,
        hidden_notes: 0,
        archived_notes: 0,
        starred_notes: 0,
        notes_by_type: HashMap::new(),
        notes_by_category: HashMap::new(),
        total_categories: categories.len(),
        notes_with_location: 0,
        avg_word_count: 0,
        notes_with_attachments: 0,
        ai_generated_notes: 0,
        uncategorized_notes: 0,
        created_this_week: 0,
        updated_this_week: 0,
        overdue_tasks: 0,
        core_priority_notes: 0,
        scheduled_for_deletion: 0,
    };

    let mut total_words: usize = 0;

    for note in &all_notes {
        if note.object_type == ObjectType::Commentary {
            continue;
        }
        if note.metadata.lifecycle.marked_for_deletion_at.is_some() {
            stats.scheduled_for_deletion += 1;
            continue;
        }
        stats.total_notes += 1;
        if note.is_sorted() {
            stats.sorted_notes += 1;
        } else {
            stats.unsorted_notes += 1;
        }
        if note.metadata.lifecycle.hidden {
            stats.hidden_notes += 1;
        }
        if note.metadata.lifecycle.archived {
            stats.archived_notes += 1;
        }
        if note.metadata.classification.starred {
            stats.starred_notes += 1;
        }
        if note.location.is_some() {
            stats.notes_with_location += 1;
        }
        let type_key = note.object_type.id_prefix().to_string();
        *stats.notes_by_type.entry(type_key).or_insert(0) += 1;
        for cat in &note.categories {
            *stats.notes_by_category.entry(cat.clone()).or_insert(0) += 1;
        }

        total_words += note.body.split_whitespace().count();
        if note.asset.is_some() {
            stats.notes_with_attachments += 1;
        }
        if note.metadata.authorship.ai_generated {
            stats.ai_generated_notes += 1;
        }
        if note.categories.is_empty() {
            stats.uncategorized_notes += 1;
        }
        if note.metadata.dates.created >= week_ago {
            stats.created_this_week += 1;
        }
        if note.metadata.dates.updated >= week_ago {
            stats.updated_this_week += 1;
        }
        if note.metadata.classification.priority == Priority::Core {
            stats.core_priority_notes += 1;
        }
        if is_overdue(note, now) {
            stats.overdue_tasks += 1;
        }
    }

    stats.avg_word_count = if stats.total_notes > 0 {
        total_words / stats.total_notes
    } else {
        0
    };

    Ok(stats)
}

/// A note is an overdue task when it carries an absolute `due` date in the past and hasn't been
/// completed. Relative/anchor-based due dates are left undated here, matching the same
/// simplification `graph_analysis::resolve_note_ms` already makes.
fn is_overdue(note: &Note, now: DateTime<Utc>) -> bool {
    let Some(due_date) = note.metadata.dates.due.as_ref().and_then(|d| d.date) else {
        return false;
    };
    if note.metadata.status == Some(NoteStatus::Done) || note.metadata.dates.completed.is_some() {
        return false;
    }
    let Some(due_midnight) = due_date.and_hms_opt(0, 0, 0) else {
        return false;
    };
    let due_utc: DateTime<Utc> = chrono::TimeZone::from_utc_datetime(&Utc, &due_midnight);
    due_utc < now
}
