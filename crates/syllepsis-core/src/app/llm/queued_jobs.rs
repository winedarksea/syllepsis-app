//! Request/status/result shapes for LLM jobs the tauri layer queues and runs in the background.

use serde::{Deserialize, Serialize};

use crate::config::ModelRef;
use crate::llm::prompts::LlmTaskOptions;
use crate::llm::{LlmTask, Proposal};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct QueuedLlmJobRequest {
    pub target_note_id: String,
    pub task: LlmTask,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub model_override: Option<ModelRef>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub style_card_id: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub style_overrides: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub summary_variant: crate::llm::prompts::SummaryVariant,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub rewrite_mode: crate::llm::prompts::RewriteMode,
    /// When set, the stored commentary result will have `approves_commentary_id` pointing at this
    /// proposal. Used to auto-link a fact-check to the proposal it evaluates.
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub for_proposal_id: Option<String>,
}

impl QueuedLlmJobRequest {
    pub fn task_options(&self) -> LlmTaskOptions {
        LlmTaskOptions {
            style_card_id: self.style_card_id.clone(),
            style_overrides: self.style_overrides.clone(),
            summary_variant: self.summary_variant,
            rewrite_mode: self.rewrite_mode,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum QueuedLlmJobStatus {
    Queued,
    Running,
    Complete,
    Failed,
    /// Stopped by the user before a result was stored; any late result is discarded.
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct QueuedLlmJobResult {
    pub job_id: String,
    pub status: QueuedLlmJobStatus,
    pub target_note_id: String,
    pub task: LlmTask,
    pub proposal: Option<Proposal>,
    #[serde(default)]
    pub commentary_id: Option<String>,
    /// `auto_accept` applied the stored proposal to the note.
    #[serde(default)]
    pub auto_applied: bool,
    pub error: Option<String>,
}
