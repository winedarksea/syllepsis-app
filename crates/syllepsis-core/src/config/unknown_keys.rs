//! Unknown `_config.yaml` keys inside known sections are backend-owned, like the top-level ones.

use super::Config;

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
