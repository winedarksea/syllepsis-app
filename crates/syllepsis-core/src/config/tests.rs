//! Unit tests for `config` sub-configs, kept out of config.rs to hold it under 500 lines.

mod embedding_config_tests {
    use super::super::*;

    #[test]
    fn default_embedding_model_is_embeddinggemma_at_256_dimensions() {
        let config = EmbeddingConfig::default();
        assert_eq!(config.model_id, crate::onnx::manifest::EMBEDDINGGEMMA_ID);
        assert_eq!(config.dimensions, 256);
        assert_eq!(config.matryoshka_dims, Some(256));
    }

    #[test]
    fn legacy_qwen_model_id_migrates_to_embeddinggemma() {
        let mut config = EmbeddingConfig {
            model_id: crate::onnx::manifest::LEGACY_QWEN3_EMBEDDING_ID.to_string(),
            dimensions: 1_024,
            matryoshka_dims: Some(1_024),
            ..EmbeddingConfig::default()
        };

        assert!(config.migrate_legacy_model_id());
        assert_eq!(config.model_id, crate::onnx::manifest::EMBEDDINGGEMMA_ID);
        assert_eq!(config.dimensions, 256);
        assert_eq!(config.matryoshka_dims, Some(256));
        assert!(!config.migrate_legacy_model_id());
    }
}

mod publish_config_tests {
    use super::super::*;

    #[test]
    fn normalize_strips_trailing_slashes_and_clears_empty() {
        let mut cfg = PublishConfig {
            base_url: Some("https://example.com/book///".to_string()),
            ..Default::default()
        };
        cfg.normalize();
        assert_eq!(cfg.base_url.as_deref(), Some("https://example.com/book"));

        let mut cfg = PublishConfig {
            base_url: Some("///".to_string()),
            ..Default::default()
        };
        cfg.normalize();
        assert_eq!(cfg.base_url, None);
    }

    #[test]
    fn default_page_mode_is_per_chapter() {
        assert_eq!(PublishConfig::default().page_mode, PageMode::PerChapter);
    }
}

mod llm_routing_tests {
    use super::super::*;

    #[test]
    fn old_configs_without_import_split_deserialize_to_the_local_default() {
        let json = r#"{"summarize": {"provider": "anthropic", "model": "claude-sonnet"}}"#;
        let routing: LlmRouting = serde_json::from_str(json).unwrap();
        assert_eq!(routing.summarize.provider, "anthropic");
        assert_eq!(routing.import_split, ModelRef::local_builtin());
    }
}
