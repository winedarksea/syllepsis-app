use super::*;

fn assert_out_of_range(result: Result<(), ConfigValidationError>, expected_setting: &str) {
    match result {
        Err(ConfigValidationError::OutOfRange { setting, .. }) => {
            assert_eq!(setting, expected_setting)
        }
        other => panic!("expected {expected_setting} to be out of range, got {other:?}"),
    }
}

#[test]
fn default_config_passes_validation() {
    Config::default().validate().unwrap();
}

#[test]
fn zero_deletion_delay_is_refused_because_it_purges_the_trash() {
    let cleanup = CleanupConfig {
        deletion_delay_days: 0,
        ..CleanupConfig::default()
    };
    assert_out_of_range(cleanup.validate(), "cleanup.deletion_delay_days");
}

#[test]
fn zero_default_vanish_days_is_refused_because_notes_would_vanish_at_once() {
    let cleanup = CleanupConfig {
        default_vanish_days: 0,
        ..CleanupConfig::default()
    };
    assert_out_of_range(cleanup.validate(), "cleanup.default_vanish_days");
}

#[test]
fn overflowing_day_counts_are_refused() {
    let cleanup = CleanupConfig {
        default_vanish_days: u32::MAX,
        ..CleanupConfig::default()
    };
    assert_out_of_range(cleanup.validate(), "cleanup.default_vanish_days");
}

#[test]
fn zero_is_accepted_where_it_is_meaningful() {
    let privacy = PrivacyConfig {
        unlock_delay_hours: 0,
        confirmation_delay_hours: 0,
        pin_idle_relock_minutes: 0,
        ..PrivacyConfig::default()
    };
    privacy.validate().unwrap();
    let cleanup = CleanupConfig {
        todo_archive_days: 0,
        ..CleanupConfig::default()
    };
    cleanup.validate().unwrap();
    let sync = SyncConfig {
        external_edit_skew_secs: 0,
        ..SyncConfig::default()
    };
    sync.validate().unwrap();
}

#[test]
fn negative_external_edit_skew_is_refused() {
    let sync = SyncConfig {
        external_edit_skew_secs: -1,
        ..SyncConfig::default()
    };
    assert_out_of_range(sync.validate(), "sync.external_edit_skew_secs");
}

#[test]
fn zero_watcher_batch_timings_are_refused() {
    let mut sync = SyncConfig::default();
    sync.external_change_watcher.quiet_period_milliseconds = 0;
    assert_out_of_range(
        sync.validate(),
        "sync.external_change_watcher.quiet_period_milliseconds",
    );
}

#[test]
fn a_racy_mtime_window_below_fat_granularity_or_above_a_minute_is_refused() {
    for window in [0, 1_999, 60_001] {
        let sync = SyncConfig {
            folder_listing_racy_mtime_window_milliseconds: window,
            ..SyncConfig::default()
        };
        assert_out_of_range(
            sync.validate(),
            "sync.folder_listing_racy_mtime_window_milliseconds",
        );
    }
}

#[test]
fn mass_deletion_guard_fraction_outside_zero_to_one_is_refused() {
    for fraction in [f64::NAN, -0.1, 1.5] {
        let mut sync = SyncConfig::default();
        sync.mass_deletion_guard.max_deletion_fraction_per_pass = fraction;
        assert_out_of_range(
            sync.validate(),
            "sync.mass_deletion_guard.max_deletion_fraction_per_pass",
        );
    }
}

#[test]
fn non_finite_and_out_of_range_search_floats_are_refused() {
    let nan_bm25 = SearchConfig {
        bm25_b: f32::NAN,
        ..SearchConfig::default()
    };
    assert_out_of_range(nan_bm25.validate(), "search.bm25_b");
    let negative_rrf = SearchConfig {
        rrf_k: -1.0,
        ..SearchConfig::default()
    };
    assert_out_of_range(negative_rrf.validate(), "search.rrf_k");
    let infinite_upweight = SearchConfig {
        category_upweight: f32::INFINITY,
        ..SearchConfig::default()
    };
    assert_out_of_range(infinite_upweight.validate(), "search.category_upweight");
}

#[test]
fn rrf_vector_weight_must_be_finite_and_positive() {
    for refused_weight in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        let search = SearchConfig {
            rrf_vector_weight: refused_weight,
            ..SearchConfig::default()
        };
        assert_out_of_range(search.validate(), "search.rrf_vector_weight");
    }
    assert!(SearchConfig::default().validate().is_ok());
}

#[test]
fn zero_result_limit_and_zero_max_new_tokens_are_refused() {
    let search = SearchConfig {
        result_limit: 0,
        ..SearchConfig::default()
    };
    assert_out_of_range(search.validate(), "search.result_limit");
    let llm = LlmConfig {
        max_new_tokens: 0,
        ..LlmConfig::default()
    };
    assert_out_of_range(llm.validate(), "llm.max_new_tokens");
}

#[test]
fn chunk_overlap_must_stay_below_the_chunk_limit() {
    let embedding = EmbeddingConfig {
        chunk_token_limit: 64,
        chunk_overlap_tokens: 64,
        ..EmbeddingConfig::default()
    };
    assert_eq!(
        embedding.validate(),
        Err(ConfigValidationError::ChunkOverlapNotBelowLimit {
            overlap: 64,
            limit: 64
        })
    );
    let zero_matryoshka = EmbeddingConfig {
        matryoshka_dims: Some(0),
        ..EmbeddingConfig::default()
    };
    assert_out_of_range(zero_matryoshka.validate(), "embedding.matryoshka_dims");
}

#[test]
fn error_message_names_the_setting_and_its_range() {
    let cleanup = CleanupConfig {
        deletion_delay_days: 0,
        ..CleanupConfig::default()
    };
    assert_eq!(
        cleanup.validate().unwrap_err().to_string(),
        "cleanup.deletion_delay_days must be between 1 and 36500 (got 0)"
    );
}

#[test]
fn related_minimum_similarity_and_graph_embedded_fraction_must_be_fractions() {
    let search = SearchConfig {
        related_minimum_similarity: 1.5,
        ..SearchConfig::default()
    };
    assert_out_of_range(search.validate(), "search.related_minimum_similarity");
    let graph = crate::config::GraphConfig {
        minimum_embedded_fraction: f32::NAN,
        ..Default::default()
    };
    assert_out_of_range(graph.validate(), "graph.minimum_embedded_fraction");
    assert!(crate::config::GraphConfig::default().validate().is_ok());
}

#[test]
fn a_zero_unify_input_cap_is_refused_because_no_merge_could_be_drafted() {
    let llm = LlmConfig {
        unify_max_input_chars: 0,
        ..LlmConfig::default()
    };
    assert_out_of_range(llm.validate(), "llm.unify_max_input_chars");
}

#[test]
fn max_passages_per_hit_defaults_to_two_and_refuses_more_than_its_ceiling() {
    assert_eq!(SearchConfig::default().max_passages_per_hit, 2);
    let passages_off = SearchConfig {
        max_passages_per_hit: 0,
        ..SearchConfig::default()
    };
    assert!(passages_off.validate().is_ok());
    let too_many = SearchConfig {
        max_passages_per_hit: *SearchConfig::MAX_PASSAGES_PER_HIT_RANGE.end() + 1,
        ..SearchConfig::default()
    };
    assert_out_of_range(too_many.validate(), "search.max_passages_per_hit");
    // A config saved before the setting existed loads with the default.
    let older: SearchConfig = serde_yaml::from_str("result_limit: 50\n").unwrap();
    assert_eq!(older.max_passages_per_hit, 2);
}
