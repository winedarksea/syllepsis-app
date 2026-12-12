//! Prompt templates: turning a note + task into the `(system, user)` pair of an [`LlmRequest`].
//!
//! The system prompt ([`system_prompts`], text in `defaults/<task>.txt`) fixes the model's role,
//! what its reply is used for, and its output contract. The user turn ([`user_prompt`]) carries
//! the note in named tags, controls first and source last, so instructions sitting inside a note
//! are visibly material rather than part of the request.
//!
//! [`LlmRequest`]: crate::llm::LlmRequest

mod system_prompts;
mod user_prompt;

use serde::{Deserialize, Serialize};

use crate::llm::task::LlmTask;
use crate::model::Note;

pub use system_prompts::{default_system_prompt, resolve_system_prompt};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum SummaryVariant {
    #[default]
    Plain,
    Mnemonic,
    Acrostic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum RewriteMode {
    #[default]
    Standard,
    Simplify,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptStyleCard {
    pub id: String,
    pub name: String,
    pub short_description: String,
    pub verbosity: String,
    pub perspective: String,
    pub reading_level: String,
    pub voice: String,
    pub patterns: Vec<String>,
    pub exemplars: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LlmTaskOptions {
    pub style_card_id: Option<String>,
    pub style_card: Option<PromptStyleCard>,
    pub style_overrides: Option<String>,
    pub summary_variant: SummaryVariant,
    pub rewrite_mode: RewriteMode,
    /// Lets the shell stop a local decode (cancel button or job timeout); never serialized.
    #[serde(skip)]
    pub cancellation: crate::llm::cancellation::LlmCancellationFlag,
}

/// Build the `(system, user)` prompt pair for `task` over `note`. For category suggestion and
/// import splitting the book's existing categories are offered so the model can reuse them
/// instead of inventing near-duplicates.
pub fn build(task: LlmTask, note: &Note, known_categories: &[String]) -> (String, String) {
    build_with_options(
        task,
        note,
        known_categories,
        &LlmTaskOptions::default(),
        None,
    )
}

/// `system_prompt_override` is the book's override for `task` (see [`resolve_system_prompt`]).
/// It replaces only the system prompt: the user turn (note text, known categories, style card,
/// per-run options) is still assembled here, so an override cannot drop the note itself.
pub fn build_with_options(
    task: LlmTask,
    note: &Note,
    known_categories: &[String],
    options: &LlmTaskOptions,
    system_prompt_override: Option<&str>,
) -> (String, String) {
    let system = resolve_system_prompt(task, system_prompt_override);
    let user = user_prompt::build_user_prompt(task, note, known_categories, options);
    (system, user)
}

#[cfg(test)]
mod tests;
