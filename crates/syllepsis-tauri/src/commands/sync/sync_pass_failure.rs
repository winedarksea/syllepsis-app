//! Why a sync pass failed, keeping a mass-deletion refusal structured so the UI can ask the user to
//! confirm or keep the files and retry against the same destination.

use super::*;
use syllepsis_core::sync::MassDeletionRefusal;
use syllepsis_core::CoreError;

/// A failed sync pass. Serialized `{"kind": "message", "detail": "..."}` or
/// `{"kind": "mass_deletion_refused", "detail": {MassDeletionRefusal}}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum SyncPassFailure {
    Message(String),
    /// Nothing was touched; the refusal names the destination and every path.
    MassDeletionRefused(Box<MassDeletionRefusal>),
}

impl From<String> for SyncPassFailure {
    fn from(message: String) -> Self {
        SyncPassFailure::Message(message)
    }
}

impl From<CoreError> for SyncPassFailure {
    fn from(error: CoreError) -> Self {
        match error {
            CoreError::MassDeletionRefused(refusal) => {
                SyncPassFailure::MassDeletionRefused(refusal)
            }
            other => SyncPassFailure::Message(other.to_string()),
        }
    }
}

impl std::fmt::Display for SyncPassFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SyncPassFailure::Message(message) => f.write_str(message),
            SyncPassFailure::MassDeletionRefused(refusal) => write!(f, "{refusal}"),
        }
    }
}

impl SyncPassFailure {
    /// The plain message, when this is not a refusal (for matching skip reasons).
    pub fn message(&self) -> Option<&str> {
        match self {
            SyncPassFailure::Message(message) => Some(message),
            SyncPassFailure::MassDeletionRefused(_) => None,
        }
    }
}
