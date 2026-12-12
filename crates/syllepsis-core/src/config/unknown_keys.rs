//! Unknown `_config.yaml` keys inside known sections are backend-owned, like the top-level ones.

use serde_yaml::{Mapping, Value};

use super::llm::is_usable_prompt_override_entry;
use super::Config;
use crate::error::{CoreError, CoreResult};

const LLM_SECTION_KEY: &str = "llm";
const PROMPT_OVERRIDES_KEY: &str = "prompt_overrides";

/// The parts of `llm.prompt_overrides` in `_config.yaml` that the typed map skips on read:
/// entries naming a task this build does not know (written by a newer build), and entries or a
/// whole value of the wrong shape (a list, a nested map, a number). The client only ever sees
/// tasks it can show; every config write splices these back in from the file it replaces, so
/// this build never deletes a newer build's prompt or a hand-edit it could not read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SkippedPromptOverrides {
    /// Skipped entries of a well-formed mapping.
    skipped_entries: Mapping,
    /// The whole value, when it was neither a mapping nor null.
    unreadable_whole_value: Option<Value>,
}

impl SkippedPromptOverrides {
    /// The skipped `prompt_overrides` parts in `config_yaml`, the text of `_config.yaml`.
    pub fn from_config_yaml(config_yaml: &str) -> CoreResult<Self> {
        let raw_config: Value = serde_yaml::from_str(config_yaml)?;
        let Some(raw_overrides) = raw_config
            .get(LLM_SECTION_KEY)
            .and_then(|llm| llm.get(PROMPT_OVERRIDES_KEY))
        else {
            return Ok(SkippedPromptOverrides::default());
        };
        let skipped = match raw_overrides {
            Value::Null => SkippedPromptOverrides::default(),
            Value::Mapping(raw_entries) => SkippedPromptOverrides {
                skipped_entries: raw_entries
                    .iter()
                    .filter(|(task, prompt)| !is_usable_prompt_override_entry(task, prompt))
                    .map(|(task, prompt)| (task.clone(), prompt.clone()))
                    .collect(),
                unreadable_whole_value: None,
            },
            unreadable => SkippedPromptOverrides {
                skipped_entries: Mapping::new(),
                unreadable_whole_value: Some(unreadable.clone()),
            },
        };
        Ok(skipped)
    }

    fn is_empty(&self) -> bool {
        self.skipped_entries.is_empty() && self.unreadable_whole_value.is_none()
    }

    /// `config` as `_config.yaml` text with these parts put back into `llm.prompt_overrides`.
    /// A value the client wrote for the same task wins over a skipped entry: the user replaced a
    /// prompt this build could not read. An unreadable whole value cannot be merged with
    /// overrides the client wrote, so that save is refused rather than deleting the hand edit.
    pub fn serialize_config_with_them(&self, config: &Config) -> CoreResult<String> {
        if self.is_empty() {
            return Ok(serde_yaml::to_string(config)?);
        }
        let mut serialized = serde_yaml::to_value(config)?;
        let not_a_mapping =
            || CoreError::InvalidBook("the config did not serialize as a YAML mapping".into());
        let llm = serialized
            .as_mapping_mut()
            .ok_or_else(not_a_mapping)?
            .entry(Value::from(LLM_SECTION_KEY))
            .or_insert_with(|| Value::Mapping(Mapping::new()))
            .as_mapping_mut()
            .ok_or_else(not_a_mapping)?;
        if let Some(unreadable_whole_value) = &self.unreadable_whole_value {
            if llm.contains_key(PROMPT_OVERRIDES_KEY) {
                return Err(CoreError::InvalidBook(format!(
                    "not saved: `{LLM_SECTION_KEY}.{PROMPT_OVERRIDES_KEY}` in _config.yaml is \
                     not a mapping of task to prompt, so the prompt overrides cannot be saved \
                     without deleting it; fix or remove it in the file first"
                )));
            }
            llm.insert(
                Value::from(PROMPT_OVERRIDES_KEY),
                unreadable_whole_value.clone(),
            );
            return Ok(serde_yaml::to_string(&serialized)?);
        }
        let overrides = llm
            .entry(Value::from(PROMPT_OVERRIDES_KEY))
            .or_insert_with(|| Value::Mapping(Mapping::new()))
            .as_mapping_mut()
            .ok_or_else(not_a_mapping)?;
        for (task, prompt) in &self.skipped_entries {
            overrides
                .entry(task.clone())
                .or_insert_with(|| prompt.clone());
        }
        Ok(serde_yaml::to_string(&serialized)?)
    }
}

impl Config {
    /// Put back the unknown keys each sub-config of `previous` (the config on disk) carried. A
    /// settings save replaces whole sub-configs with what the client sent, which may lack keys a
    /// newer build wrote; the client never owns them, so the stored ones always win.
    pub fn restore_nested_unknown_keys_from(&mut self, previous: &Config) {
        self.markdown.extra = previous.markdown.extra.clone();
        self.summary.extra = previous.summary.extra.clone();
        self.cleanup.extra = previous.cleanup.extra.clone();
        self.privacy.extra = previous.privacy.extra.clone();
        self.embedding.extra = previous.embedding.extra.clone();
        self.embedding.passages.extra = previous.embedding.passages.extra.clone();
        self.embedding.images.extra = previous.embedding.images.extra.clone();
        self.search.extra = previous.search.extra.clone();
        self.graph.extra = previous.graph.extra.clone();
        self.graph.semantic_layout.extra = previous.graph.semantic_layout.extra.clone();
        self.graph.automatic_layout.extra = previous.graph.automatic_layout.extra.clone();
        self.graph.layout_geometry.extra = previous.graph.layout_geometry.extra.clone();
        self.graph.timeline_layout.extra = previous.graph.timeline_layout.extra.clone();
        self.graph.unembedded_note_placement.extra =
            previous.graph.unembedded_note_placement.extra.clone();
        self.llm.extra = previous.llm.extra.clone();
        self.llm.routing.extra = previous.llm.routing.extra.clone();
        self.sync.extra = previous.sync.extra.clone();
        self.publish.extra = previous.publish.extra.clone();
        self.book_render.extra = previous.book_render.extra.clone();
        self.overlap.extra = previous.overlap.extra.clone();
        self.merge.extra = previous.merge.extra.clone();
        self.placement.extra = previous.placement.extra.clone();
        self.import_duplicates.extra = previous.import_duplicates.extra.clone();
        self.notebox_badges.extra = previous.notebox_badges.extra.clone();
        self.extra = previous.extra.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_unknown_config_keys_survive_a_yaml_round_trip_and_a_sub_config_replacement() {
        let stored: Config = serde_yaml::from_str(
            "summary:\n  max_chars: 300\n  new_knob: 2\nllm:\n  routing:\n    future_task:\n      provider: local\n      model: m\n",
        )
        .unwrap();
        assert_eq!(stored.summary.max_chars, 300);
        assert_eq!(stored.summary.extra["new_knob"], serde_yaml::Value::from(2));
        assert!(stored.llm.routing.extra.contains_key("future_task"));

        let reparsed: Config =
            serde_yaml::from_str(&serde_yaml::to_string(&stored).unwrap()).unwrap();
        assert_eq!(reparsed.summary.extra, stored.summary.extra);
        assert_eq!(reparsed.llm.routing.extra, stored.llm.routing.extra);

        // A settings save that sends a fresh sub-config without the unknown key.
        let mut candidate = stored.clone();
        candidate.summary = crate::config::SummaryConfig {
            max_chars: 400,
            ..Default::default()
        };
        candidate.restore_nested_unknown_keys_from(&stored);
        assert_eq!(candidate.summary.max_chars, 400);
        assert_eq!(
            candidate.summary.extra["new_knob"],
            serde_yaml::Value::from(2)
        );
    }

    #[test]
    fn unknown_image_embedding_keys_survive_a_sub_config_replacement() {
        let stored: Config =
            serde_yaml::from_str("embedding:\n  images:\n    future_knob: 3\n").unwrap();
        let mut candidate = stored.clone();
        candidate.embedding.images = Default::default();
        candidate.restore_nested_unknown_keys_from(&stored);
        assert_eq!(
            candidate.embedding.images.extra["future_knob"],
            serde_yaml::Value::from(3)
        );
    }
}
