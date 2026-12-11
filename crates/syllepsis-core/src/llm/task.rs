//! The set of LLM-assisted tasks Syllepsis routes per the model-router pattern.
//!
//! Each [`LlmTask`] is one job a model can do on a note. The task drives three things: which
//! provider/model it routes to ([`crate::config::LlmRouting`]), which prompt template builds the request
//! ([`super::prompts`]), and how the response is interpreted ([`super::service`]). Keeping the
//! taxonomy in one small enum means adding a task is a single, well-typed change.

use serde::{Deserialize, Serialize};

use crate::config::{LlmRouting, ModelRef};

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

    /// The configured provider/model this task routes to.
    pub fn model_ref(self, routing: &LlmRouting) -> &ModelRef {
        match self {
            LlmTask::Summarize => &routing.summarize,
            LlmTask::FactCheck => &routing.fact_check,
            LlmTask::DevilsAdvocate => &routing.devils_advocate,
            LlmTask::Grammar => &routing.grammar,
            LlmTask::CategorySuggest => &routing.category_suggest,
            LlmTask::Rewrite => &routing.rewrite,
            // Use the rewrite route until routing config grows a dedicated slot. This keeps the
            // task available without changing existing book config schemas.
            LlmTask::GenerateFromSummary => &routing.rewrite,
            LlmTask::ImportSplit => &routing.import_split,
            // Unifying is a rewrite of several notes into one, so it shares the rewrite model
            // until the book sets its own slot.
            LlmTask::Unify => routing.unify.as_ref().unwrap_or(&routing.rewrite),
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
    fn routes_each_task_to_its_model() {
        let routing = LlmRouting::default();
        assert_eq!(
            LlmTask::FactCheck.model_ref(&routing).model,
            crate::onnx::manifest::BUNDLED_LLM_ID
        );
        assert_eq!(
            LlmTask::Summarize.model_ref(&routing).provider,
            crate::llm::selection::LOCAL_PROVIDER
        );
        assert_eq!(
            LlmTask::Summarize.model_ref(&routing).model,
            crate::onnx::manifest::BUNDLED_LLM_ID
        );
    }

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
    fn unify_shares_the_rewrite_route_until_its_own_slot_is_set() {
        let mut routing = LlmRouting {
            rewrite: ModelRef::new("anthropic", "rewrite-model"),
            ..LlmRouting::default()
        };
        assert_eq!(LlmTask::Unify.model_ref(&routing).model, "rewrite-model");
        routing.unify = Some(ModelRef::new("anthropic", "unify-model"));
        assert_eq!(LlmTask::Unify.model_ref(&routing).model, "unify-model");
    }

    #[test]
    fn serde_uses_snake_case() {
        let json = serde_json::to_string(&LlmTask::DevilsAdvocate).unwrap();
        assert_eq!(json, "\"devils_advocate\"");
        let json = serde_json::to_string(&LlmTask::GenerateFromSummary).unwrap();
        assert_eq!(json, "\"generate_from_summary\"");
    }
}
