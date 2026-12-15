//! Markdown handling: frontmatter (de)serialization, the Syllepsis inline dialect, and a
//! pulldown-cmark parser wrapper.

pub mod checklist;
pub mod dialect;
pub mod frontmatter;
pub mod parser;

pub use checklist::{
    checklist_items, checklist_progress, checklist_summary, located_checklist_items, ChecklistItem,
    ChecklistProgress, ChecklistSummary, LocatedChecklistItem,
};
pub use dialect::Cloze;
pub use frontmatter::{
    parse_note, serialize_frontmatter_document, serialize_note, split_frontmatter,
};
pub use parser::{
    heading_spans, section_anchors, to_html, visible_heading_spans, HeadingSpan, SectionAnchor,
};
