//! What the user must hear after a book opens, carried in `BookInfo::sync_notice`.

use syllepsis_core::storage::Book;

/// Run the open-time expired-trash purge on `book` and return what the user must hear about it.
/// The purge is a privacy pass, so it runs before the book is shown. A refused deletion delay
/// (a hand-edited `cleanup.deletion_delay_days`) keeps every trashed note forever, which the user
/// can only fix once told; other outcomes (purged ids, lock-delay skips) are routine.
pub(crate) fn open_time_trash_purge_notice(book: &Book) -> Option<String> {
    match syllepsis_core::app::lifecycle::purge_expired_now(book) {
        Ok(outcome) => outcome.deletion_delay_rejected.map(|refusal| {
            format!("Trash was not emptied: {refusal}. Fix the deletion delay in Settings.")
        }),
        Err(error) => {
            tracing::warn!(error = %error, "expired trash purge on open failed");
            None
        }
    }
}

/// Both notices, one per paragraph, when an open produced more than one.
pub(crate) fn combine_open_notices(
    earlier: Option<String>,
    later: Option<String>,
) -> Option<String> {
    match (earlier, later) {
        (Some(earlier), Some(later)) => Some(format!("{earlier}\n\n{later}")),
        (earlier, later) => earlier.or(later),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_deletion_delay_reaches_the_open_notice() {
        let directory = tempfile::tempdir().unwrap();
        let mut book = Book::create(directory.path().join("book"), "Purge").unwrap();
        assert_eq!(open_time_trash_purge_notice(&book), None);
        // A hand-edited zero: the delay-based purge is refused, and the user must be told.
        book.config.cleanup.deletion_delay_days = 0;
        let notice = open_time_trash_purge_notice(&book).expect("a notice for the refusal");
        assert!(notice.starts_with("Trash was not emptied"), "{notice}");
    }

    #[test]
    fn notices_combine_into_one_paragraph_each() {
        assert_eq!(combine_open_notices(None, None), None);
        assert_eq!(
            combine_open_notices(Some("a".into()), None).as_deref(),
            Some("a")
        );
        assert_eq!(
            combine_open_notices(None, Some("b".into())).as_deref(),
            Some("b")
        );
        assert_eq!(
            combine_open_notices(Some("a".into()), Some("b".into())).as_deref(),
            Some("a\n\nb")
        );
    }
}
