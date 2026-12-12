//! Built-in system prompts, one plain-text file per task under `defaults/`, so the wording reads
//! and diffs as prose. Each says what the reply is used for, how to treat the tagged note, which
//! markup must survive, and the exact output form its consumer parses.

use crate::llm::task::LlmTask;

/// Built-in system prompt per task (role + output contract). A book may replace it whole
/// (`LlmConfig::prompt_overrides`); Settings shows this text for "Restore default".
pub fn default_system_prompt(task: LlmTask) -> &'static str {
    let text: &'static str = match task {
        LlmTask::Summarize => include_str!("defaults/summarize.txt"),
        LlmTask::FactCheck => include_str!("defaults/fact_check.txt"),
        LlmTask::DevilsAdvocate => include_str!("defaults/devils_advocate.txt"),
        LlmTask::Grammar => include_str!("defaults/grammar.txt"),
        LlmTask::CategorySuggest => include_str!("defaults/category_suggest.txt"),
        LlmTask::Rewrite => include_str!("defaults/rewrite.txt"),
        LlmTask::GenerateFromSummary => include_str!("defaults/generate_from_summary.txt"),
        LlmTask::ImportSplit => include_str!("defaults/import_split.txt"),
        LlmTask::Unify => include_str!("defaults/unify.txt"),
    };
    text.trim_end()
}

/// The system prompt actually sent: a non-blank book override replaces the default whole, since
/// the user owns the entire wording. A blank override (e.g. a textarea cleared by mistake) would
/// send the model no role or output contract at all, so it falls back to the default.
pub fn resolve_system_prompt(task: LlmTask, system_prompt_override: Option<&str>) -> String {
    match system_prompt_override {
        Some(override_text) if !override_text.trim().is_empty() => override_text.to_string(),
        _ => default_system_prompt(task).to_string(),
    }
}
