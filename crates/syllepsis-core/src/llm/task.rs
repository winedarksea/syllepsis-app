//! The set of LLM-assisted tasks Syllepsis routes per the model-router pattern.
//!
//! Each [`LlmTask`] is one job a model can do on a note. The task drives three things: which
//! provider/model it routes to ([`crate::config::LlmRouting`]), which prompt template builds the request
//! ([`super::prompts`]), and how the response is interpreted ([`super::service`]). Keeping the
//! taxonomy in one small enum means adding a task is a single, well-typed change.

use serde::{Deserialize, Serialize};

/// One LLM-assisted operation on a note.
// `Ord` lets the task key a `BTreeMap` (per-book prompt overrides) with a stable YAML order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum LlmTask {
    /// Condense the note into a short summary (the flashcard front / chapter blurb).
    Summarize,
    /// Check the note's claims and flag anything dubious or unsupported.
    FactCheck,
    /// Argue the strongest counter-case to the note (the devil's advocate).
    DevilsAdvocate,
    /// Fix grammar/spelling/clarity without changing meaning.
    Grammar,
    /// Suggest categories (`#tags`) the note should belong to.
    CategorySuggest,
    /// Rewrite the body (e.g. toward a target style) while preserving substance.
    Rewrite,
    /// Expand the current summary into a note body, optionally following a style card.
    GenerateFromSummary,
    /// Split a chunk of imported text into small notes (JSON array of title/body/categories).
    ImportSplit,
    /// Draft one body from a merge's target and source notes (the merge preview's "Draft with
    /// AI"). Its result fills the editable preview and is never stored as commentary.
    Unify,
}

impl LlmTask {
    /// Every task, in declaration order (e.g. for listing default prompts in Settings).
    pub const ALL: [LlmTask; 9] = [
        LlmTask::Summarize,
        LlmTask::FactCheck,
        LlmTask::DevilsAdvocate,
        LlmTask::Grammar,
        LlmTask::CategorySuggest,
        LlmTask::Rewrite,
        LlmTask::GenerateFromSummary,
        LlmTask::ImportSplit,
        LlmTask::Unify,
    ];

    /// Stable snake_case identifier (matches the serde representation).
    pub fn as_str(self) -> &'static str {
        match self {
            LlmTask::Summarize => "summarize",
            LlmTask::FactCheck => "fact_check",
            LlmTask::DevilsAdvocate => "devils_advocate",
            LlmTask::Grammar => "grammar",
            LlmTask::CategorySuggest => "category_suggest",
            LlmTask::Rewrite => "rewrite",
            LlmTask::GenerateFromSummary => "generate_from_summary",
            LlmTask::ImportSplit => "import_split",
            LlmTask::Unify => "unify",
        }
    }

    /// Whether accepting this task's proposal replaces the note body (Grammar/Rewrite) versus
    /// attaching an annotation alongside it (the rest).
    pub fn replaces_body(self) -> bool {
        matches!(
            self,
            LlmTask::Grammar | LlmTask::Rewrite | LlmTask::GenerateFromSummary
        )
    }

    /// Whether the result is built from (GenerateFromSummary) or replaces (Summarize) the
    /// summary, so a summary edit during generation makes the result stale. Body-revision tasks
    /// only show the summary as context and keep their body-only staleness check.
    pub fn result_depends_on_summary(self) -> bool {
        matches!(self, LlmTask::Summarize | LlmTask::GenerateFromSummary)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_replacing_tasks_are_grammar_and_rewrite() {
        assert!(LlmTask::Grammar.replaces_body());
        assert!(LlmTask::Rewrite.replaces_body());
        assert!(LlmTask::GenerateFromSummary.replaces_body());
        assert!(!LlmTask::FactCheck.replaces_body());
        assert!(!LlmTask::Summarize.replaces_body());
        // A unify draft fills the merge preview; it never replaces a stored body by itself.
        assert!(!LlmTask::Unify.replaces_body());
    }

    #[test]
    fn serde_uses_snake_case() {
        let json = serde_json::to_string(&LlmTask::DevilsAdvocate).unwrap();
        assert_eq!(json, "\"devils_advocate\"");
        let json = serde_json::to_string(&LlmTask::GenerateFromSummary).unwrap();
        assert_eq!(json, "\"generate_from_summary\"");
    }
}
