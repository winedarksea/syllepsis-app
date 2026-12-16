//! Domain object model: note/category/world types and the full metadata schema.
//!
//! Re-exports the commonly used types so callers write `model::Note` rather than
//! `model::note::Note`.

pub mod category;
pub mod classification;
pub mod commentary;
pub mod encryption;
pub mod metadata;
pub mod note;
pub mod object_type;
pub mod prior;
pub mod style_card;
pub mod world;

pub use category::Category;
pub use classification::{
    Basis, Checkability, Classification, ClassificationKind, Priority, Stability,
};
pub use commentary::{
    CommentaryKind, CommentaryMetadata, CommentaryReviewWarning, CommentarySource,
    CommentaryStatus, CommentaryTargetField, FactCheckAssessment,
};
pub use encryption::{EncryptionMeta, ALGORITHM_XCHACHA20POLY1305, ENCRYPTION_META_VERSION};
pub use metadata::{
    Authorship, DateMetadata, FlexDate, ForkInfo, ImportBatchOrigin, Kanban, Lifecycle, LockMode,
    Metadata, NoteOrigin, NoteStatus, NoteVisibility, PackMembership, SourceOrigin,
    TaskContinuationRecord, TaskHandoff, TaskHandoffRecord, TaskHistoryEvent, TaskHistoryEventKind,
    SOURCE_KIND_PDF, SOURCE_KIND_TEXT,
};
pub use note::{AssetMetadata, Note, SummaryWarning};
pub use object_type::ObjectType;
pub use prior::{PriorEdge, PriorKind, PriorRef};
pub use style_card::StyleCard;
pub use world::{SpatialRegion, World, WorldKind, DEFAULT_WORLD_ID};

#[cfg(test)]
mod tests_unknown_keys;

#[cfg(test)]
mod tests_nested_unknown_keys;
