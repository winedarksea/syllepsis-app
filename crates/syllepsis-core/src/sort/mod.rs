//! Sorting: build the prior-relationship tree and flatten it into book view.

pub mod book_render;
pub mod position_index;
pub mod tree;

pub use book_render::{
    flatten, render, render_hiding_categories, render_split, to_markdown, to_markdown_anchored,
    ChapterRender, RenderItem, RenderedNote, SplitRender,
};
pub use position_index::{BookPosition, BookPositionIndex};
pub use tree::{
    bridge_priors_over_removed_notes, bridged_prior_for_removed, build, CategoryNode, NoteNode,
    SortTree,
};
