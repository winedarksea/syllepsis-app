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
    fn document_token_budget_must_stay_within_its_range() {
        let range = EmbeddingConfig::MAX_DOCUMENT_TOKENS_RANGE;
        for (budget, valid) in [
            (*range.start() - 1, false),
            (*range.start(), true),
            (*range.end(), true),
            (*range.end() + 1, false),
        ] {
            let config = EmbeddingConfig {
                max_document_tokens: budget,
                ..EmbeddingConfig::default()
            };
            assert_eq!(config.validate().is_ok(), valid, "{budget}");
        }
        assert!(EmbeddingConfig::default().validate().is_ok());
    }

    #[test]
    fn every_legacy_model_id_migrates_to_embeddinggemma() {
        for legacy_id in crate::onnx::manifest::LEGACY_EMBEDDING_MODEL_IDS {
            let mut config = EmbeddingConfig {
                model_id: legacy_id.to_string(),
                dimensions: 1_024,
                matryoshka_dims: Some(1_024),
                ..EmbeddingConfig::default()
            };

            assert!(config.migrate_legacy_model_id(), "{legacy_id}");
            assert_eq!(config.model_id, crate::onnx::manifest::EMBEDDINGGEMMA_ID);
            assert_eq!(config.dimensions, 256);
            assert_eq!(config.matryoshka_dims, Some(256));
            assert!(!config.migrate_legacy_model_id());
        }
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

    #[test]
    fn an_unset_unify_slot_stays_out_of_saved_config_and_follows_rewrite() {
        let json = r#"{"rewrite": {"provider": "anthropic", "model": "claude-opus"}}"#;
        let routing: LlmRouting = serde_json::from_str(json).unwrap();
        assert_eq!(routing.unify, None);
        assert!(!serde_yaml::to_string(&routing).unwrap().contains("unify"));
        let with_slot: LlmRouting =
            serde_json::from_str(r#"{"unify": {"provider": "anthropic", "model": "m"}}"#).unwrap();
        assert_eq!(with_slot.unify, Some(ModelRef::new("anthropic", "m")));
        assert!(with_slot.extra.is_empty());
    }
}

mod sync_config_tests {
    use super::super::*;

    #[test]
    fn existing_sync_configs_without_the_embedding_share_flag_turn_it_on() {
        // Books written before the flag existed must start sharing vectors over cloud sync.
        let sync: SyncConfig = serde_yaml::from_str("enabled: true\ncrdt_backend: lww\n").unwrap();
        assert!(sync.share_embeddings_via_cloud);
        assert!(sync.extra.is_empty(), "a known key: {:?}", sync.extra);
    }

    #[test]
    fn a_disabled_embedding_share_flag_round_trips_through_yaml() {
        let sync = SyncConfig {
            share_embeddings_via_cloud: false,
            ..SyncConfig::default()
        };
        let yaml = serde_yaml::to_string(&sync).unwrap();
        let reread: SyncConfig = serde_yaml::from_str(&yaml).unwrap();
        assert!(!reread.share_embeddings_via_cloud);
        assert!(reread.validate().is_ok());
    }
}
