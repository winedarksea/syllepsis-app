//! What a remote listing says about the version of one stored file, and the precondition every
//! remote write and delete checks against it.
//!
//! A pass plans from one listing and writes later; another device or an outside tool may change a
//! file in between. Each put and delete therefore names what it expects to find
//! ([`RemoteExpectation`]) and the provider refuses with `RemoteChangedSinceListing` when the file
//! no longer matches, so a planned overwrite never lands on an edit the plan did not see.
//!
//! The same fingerprint decides when a revision learned without downloading (a cloud-index entry,
//! or this device's own sync state) may be trusted: only when the listing reports exactly the
//! fingerprint recorded alongside that revision.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::sync::provider::RemoteRevision;

/// The stored-version facts a provider's listing reports for one file. Each provider fills only
/// fields its *lister* returns, normalised identically for listings, stats and write receipts, so
/// two fingerprints of the same stored version compare equal.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RemoteFingerprint {
    pub size: u64,
    pub modified: Option<DateTime<Utc>>,
    pub etag: Option<String>,
}

impl RemoteFingerprint {
    /// True if the fingerprint changes on every rewrite, not just on size changes. A size-only
    /// fingerprint matches a same-length edit, so it never vouches for a revision on its own.
    pub fn identifies_stored_version(&self) -> bool {
        self.modified.is_some() || self.etag.is_some()
    }
}

/// What a write or delete expects to find at its path: what this pass listed there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteExpectation {
    /// Not listed: the path must still be absent.
    Absent,
    /// Listed with this fingerprint: the file must still carry it.
    Listed(RemoteFingerprint),
}

impl RemoteExpectation {
    /// Whether the file's current state (`None`: absent) is what this expectation names.
    pub fn is_met_by(&self, current: Option<&RemoteFingerprint>) -> bool {
        match (self, current) {
            (RemoteExpectation::Absent, None) => true,
            (RemoteExpectation::Listed(expected), Some(current)) => expected == current,
            _ => false,
        }
    }
}

/// What a successful write left on the remote: the content revision of the bytes written and the
/// fingerprint a later listing will report for them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PutReceipt {
    pub revision: RemoteRevision,
    /// `Some` only when the fingerprint is provably that of *our* bytes (the service's response to
    /// our own write, as on OneDrive). A stat of the
    /// target after the write may already describe another writer's file, and recording it with
    /// our revision would make that file look unchanged; such receipts carry `None`, which is
    /// never trusted, and the fingerprint is learned on a later pass (download, hash, then a stat
    /// confirming the listed version is still stored).
    pub remote_fingerprint: Option<RemoteFingerprint>,
}

/// Result of a conditional write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PutOutcome {
    Written(PutReceipt),
    /// The file no longer matched the expectation; nothing was written.
    RemoteChangedSinceListing,
}

/// Result of a conditional delete. Deleting a path that is already gone counts as `Deleted`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteOutcome {
    Deleted,
    /// The file no longer matched the expectation; nothing was deleted.
    RemoteChangedSinceListing,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fingerprint(size: u64, modified_secs: Option<i64>) -> RemoteFingerprint {
        RemoteFingerprint {
            size,
            modified: modified_secs.map(|secs| DateTime::<Utc>::from_timestamp(secs, 0).unwrap()),
            etag: None,
        }
    }

    #[test]
    fn expectation_matches_only_the_listed_state() {
        let listed = fingerprint(4, Some(10));
        let expectation = RemoteExpectation::Listed(listed.clone());
        assert!(expectation.is_met_by(Some(&listed)));
        assert!(!expectation.is_met_by(Some(&fingerprint(4, Some(11)))));
        assert!(!expectation.is_met_by(None));
        assert!(RemoteExpectation::Absent.is_met_by(None));
        assert!(!RemoteExpectation::Absent.is_met_by(Some(&listed)));
    }

    #[test]
    fn size_only_fingerprints_do_not_identify_a_version() {
        assert!(!fingerprint(4, None).identifies_stored_version());
        assert!(fingerprint(4, Some(10)).identifies_stored_version());
        let with_etag = RemoteFingerprint {
            etag: Some("e1".into()),
            ..fingerprint(4, None)
        };
        assert!(with_etag.identifies_stored_version());
    }
}
