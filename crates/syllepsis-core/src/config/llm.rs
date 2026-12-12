//! LLM settings: master switch, provider and per-task routing, plus the limits that keep model
//! output (refusal prose, runaway jobs) from turning into note data.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::llm::task::LlmTask;

/// LLM features. The default is local inference through the bundled ONNX model. If the model is
/// not cached or loadable, generation returns a clear setup error.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct LlmConfig {
    /// Master switch for cloud/local LLM calls.
    pub enabled: bool,
    /// Identifier of the configured provider: `local` (the bundled ONNX model, feature `onnx`) or
    /// a cloud/server provider (e.g. `anthropic`, `openai_compatible`).
    pub provider: String,
    /// Manifest id of the bundled local model used when `provider = "local"`.
    pub local_model: String,
    /// Maximum tokens the local model generates per call (bounds latency on CPU).
    pub max_new_tokens: usize,
    /// Accept generated proposals automatically instead of queuing them for review.
    pub auto_accept: bool,
    /// Per-task model routing.
    pub routing: LlmRouting,
    /// Caps that keep a prose reply to a category-suggest task from becoming tags.
    pub category_reply_limits: LlmCategoryReplyLimits,
    /// How long the desktop shell waits for one local-model job before giving up on it and
    /// cancelling the decode, so a stuck or very slow generation can't hold the worker forever.
    pub local_job_timeout_seconds: u64,
    /// Largest merge (target plus sources, as sent) the AI unify draft accepts, in characters.
    /// The local prefill can't be cancelled or timed out, so an oversized merge would hold the
    /// worker; a larger one is refused, never truncated, since the merge commit trashes sources.
    pub unify_max_input_chars: usize,
    /// Per-book replacements for a task's whole system prompt, keyed by the task's serde name.
    /// A blank entry means "use the built-in default" (see `llm::prompts::resolve_system_prompt`).
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "deserialize_prompt_overrides_skipping_unknown_tasks"
    )]
    pub prompt_overrides: BTreeMap<LlmTask, String>,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Default for LlmConfig {
    fn default() -> Self {
        LlmConfig {
            enabled: true,
            provider: crate::llm::selection::LOCAL_PROVIDER.to_string(),
            local_model: crate::onnx::manifest::BUNDLED_LLM_ID.to_string(),
            max_new_tokens: 2048,
            auto_accept: false,
            routing: LlmRouting::default(),
            category_reply_limits: LlmCategoryReplyLimits::default(),
            local_job_timeout_seconds: 600,
            // About 6k tokens: well inside the bundled model's context and a bounded CPU prefill.
            unify_max_input_chars: 24_000,
            prompt_overrides: BTreeMap::new(),
            extra: BTreeMap::new(),
        }
    }
}

/// Reads `prompt_overrides`, keeping only entries that name a known task and hold a string (or
/// null, meaning "no override"). `_config.yaml` syncs between devices and is hand-editable, so a
/// task added by a newer app version, a typo, or a malformed value (a list, a nested map) must
/// not make the whole config unreadable on this one. Skipped entries stay in the file: config
/// writes put them back from disk (`unknown_keys::SkippedPromptOverrides`).
fn deserialize_prompt_overrides_skipping_unknown_tasks<'de, D>(
    deserializer: D,
) -> Result<BTreeMap<LlmTask, String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    // Through `Value` rather than `Option<String>`: serde_yaml hands `~` to a String as the
    // literal text (which would replace the whole system prompt), and a typed map would fail
    // the whole config on one malformed entry.
    let raw_overrides = serde_yaml::Value::deserialize(deserializer)?;
    let raw_entries = match raw_overrides {
        serde_yaml::Value::Null => return Ok(BTreeMap::new()),
        serde_yaml::Value::Mapping(raw_entries) => raw_entries,
        _ => {
            tracing::warn!(
                "ignoring llm.prompt_overrides: expected a mapping of task to prompt (kept on disk)"
            );
            return Ok(BTreeMap::new());
        }
    };
    let mut overrides = BTreeMap::new();
    for (raw_task_name, raw_prompt) in raw_entries {
        let Some(task) = raw_task_name.as_str().and_then(llm_task_named) else {
            tracing::warn!(
                task = ?raw_task_name,
                "ignoring llm.prompt_overrides entry for an unknown task (kept on disk)"
            );
            continue;
        };
        match raw_prompt {
            serde_yaml::Value::Null => {}
            serde_yaml::Value::String(prompt) => {
                overrides.insert(task, prompt);
            }
            _ => tracing::warn!(
                task = task.as_str(),
                "ignoring llm.prompt_overrides entry whose prompt is not text (kept on disk)"
            ),
        }
    }
    Ok(overrides)
}

/// Whether a raw `prompt_overrides` entry is one the typed map keeps: a known task holding text
/// or null. Entries failing this are skipped on read and preserved on write.
pub(crate) fn is_usable_prompt_override_entry(
    raw_task_name: &serde_yaml::Value,
    raw_prompt: &serde_yaml::Value,
) -> bool {
    let names_known_task = raw_task_name
        .as_str()
        .is_some_and(|task_name| llm_task_named(task_name).is_some());
    let holds_text_or_null = matches!(
        raw_prompt,
        serde_yaml::Value::Null | serde_yaml::Value::String(_)
    );
    names_known_task && holds_text_or_null
}

/// The task whose serde name is `task_name`, if this build knows one.
fn llm_task_named(task_name: &str) -> Option<LlmTask> {
    serde_yaml::from_value::<LlmTask>(serde_yaml::Value::String(task_name.to_string())).ok()
}

impl LlmTask {
    /// The configured provider/model this task routes to. Lives beside [`LlmRouting`] so the
    /// `llm` module does not import `config` back (config already depends on `llm::task`).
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
}

impl LlmConfig {
    /// The book's system-prompt override for `task`, if one is stored (it may still be blank).
    pub fn prompt_override(&self, task: LlmTask) -> Option<&str> {
        self.prompt_overrides.get(&task).map(String::as_str)
    }
}

/// Limits on one entry of a category-suggest reply. Real tags are a few short words; a longer
/// entry is almost always the model explaining or refusing, and must not be applied as a tag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct LlmCategoryReplyLimits {
    /// Entries with more whitespace-separated words than this are dropped.
    pub max_words_per_category: usize,
    /// Entries whose normalized tag is longer than this many characters are dropped.
    pub max_chars_per_category: usize,
}

impl Default for LlmCategoryReplyLimits {
    fn default() -> Self {
        LlmCategoryReplyLimits {
            max_words_per_category: 4,
            max_chars_per_category: 40,
        }
    }
}

/// A concrete model on a concrete provider. Routing uses this instead of a bare model string so
/// "summarize locally, fact-check in cloud" is representable without guessing from model names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ModelRef {
    pub provider: String,
    pub model: String,
}

impl ModelRef {
    pub fn new(provider: impl Into<String>, model: impl Into<String>) -> ModelRef {
        ModelRef {
            provider: provider.into(),
            model: model.into(),
        }
    }

    pub fn local_builtin() -> ModelRef {
        ModelRef::new(
            crate::llm::selection::LOCAL_PROVIDER,
            crate::onnx::manifest::BUNDLED_LLM_ID,
        )
    }
}

impl Default for ModelRef {
    fn default() -> Self {
        ModelRef::local_builtin()
    }
}

/// Which model handles each task (model-router pattern). Reasoning-heavy tasks (fact check,
/// devil's advocate, rewrites) route to the most capable model; mechanical tasks (summaries,
/// grammar, category suggestions) route to the fast, inexpensive one.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct LlmRouting {
    pub summarize: ModelRef,
    pub fact_check: ModelRef,
    pub devils_advocate: ModelRef,
    pub grammar: ModelRef,
    pub category_suggest: ModelRef,
    pub rewrite: ModelRef,
    pub import_split: ModelRef,
    /// The merge preview's AI unify draft. `None` (the default) follows `rewrite`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unify: Option<ModelRef>,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Default for LlmRouting {
    fn default() -> Self {
        let local = ModelRef::local_builtin();
        LlmRouting {
            summarize: local.clone(),
            fact_check: local.clone(),
            devils_advocate: local.clone(),
            grammar: local.clone(),
            category_suggest: local.clone(),
            rewrite: local.clone(),
            import_split: local,
            unify: None,
            extra: BTreeMap::new(),
        }
    }
}
