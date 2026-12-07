//! Graph config validation, sanitization and YAML shape.
use super::*;

#[test]
fn default_graph_config_passes_validation() {
    GraphConfig::default().validate().unwrap();
}

#[test]
fn reversed_clamp_bounds_are_refused_because_clamp_would_panic() {
    let mut graph = GraphConfig::default();
    graph.semantic_layout.minimum_umap_neighbors = 60;
    graph.semantic_layout.maximum_umap_neighbors = 40;
    match graph.validate() {
        Err(ConfigValidationError::OutOfRange { setting, .. }) => {
            assert_eq!(setting, "graph.semantic_layout.minimum_umap_neighbors")
        }
        other => panic!("expected reversed neighbour bounds to be refused, got {other:?}"),
    }

    let mut graph = GraphConfig::default();
    graph.semantic_layout.minimum_kmeans_clusters = 13;
    assert!(graph.validate().is_err());

    let mut graph = GraphConfig::default();
    graph.timeline_layout.column_top_y = 0.99;
    assert!(graph.validate().is_err());
}

#[test]
fn zero_lane_gap_divisor_is_refused_because_it_divides_the_axis_span() {
    let mut graph = GraphConfig::default();
    graph.timeline_layout.minimum_lane_gap_axis_divisor = 0;
    assert!(graph.validate().is_err());
}

#[test]
fn graph_sub_sections_round_trip_through_yaml_with_partial_input() {
    let parsed: GraphConfig =
        serde_yaml::from_str("semantic_layout:\n  umap_epochs: 400\n").unwrap();
    assert_eq!(parsed.semantic_layout.umap_epochs, 400);
    assert_eq!(
        parsed.semantic_layout.maximum_semantic_edges_per_note,
        GraphSemanticLayoutConfig::default().maximum_semantic_edges_per_note
    );
    assert_eq!(
        parsed.timeline_layout.maximum_axis_ticks,
        GraphTimelineLayoutConfig::default().maximum_axis_ticks
    );
}

#[test]
fn sanitized_leaves_a_valid_config_unchanged() {
    let graph = GraphConfig::default();
    let sanitized = graph.sanitized();
    assert_eq!(sanitized.semantic_layout, graph.semantic_layout);
    assert_eq!(sanitized.automatic_layout, graph.automatic_layout);
    assert_eq!(sanitized.layout_geometry, graph.layout_geometry);
    assert_eq!(sanitized.timeline_layout, graph.timeline_layout);
    assert_eq!(
        sanitized.unembedded_note_placement,
        graph.unembedded_note_placement
    );
}

#[test]
fn sanitized_bounds_stalling_values_orders_pairs_and_replaces_nan() {
    let mut graph = GraphConfig {
        minimum_embedded_fraction: f32::NAN,
        ..GraphConfig::default()
    };
    graph.semantic_layout.umap_epochs = 1_000_000_000;
    graph.semantic_layout.minimum_kmeans_clusters = 50;
    graph.semantic_layout.maximum_kmeans_clusters = 3;
    graph.semantic_layout.maximum_louvain_resolution = f64::NAN;
    graph.automatic_layout.minimum_theme_count = 0;
    graph.automatic_layout.notes_per_theme_divisor = 0.0;
    graph.layout_geometry.cluster_island_ring_radius = -3.0;
    graph.timeline_layout.axis_padding_buckets_before = 1_000_000_000;
    graph.timeline_layout.maximum_axis_ticks = 0;
    graph.timeline_layout.minimum_lane_gap_axis_divisor = 0;
    graph.timeline_layout.focus_end_percentile = 7.0;
    graph.timeline_layout.hour_granularity_below_span_days = 400;
    graph.unembedded_note_placement.peer_offset = f32::INFINITY;

    let sanitized = graph.sanitized();
    sanitized.validate().unwrap();
    assert_eq!(sanitized.minimum_embedded_fraction, 0.9);
    assert_eq!(
        sanitized.semantic_layout.umap_epochs,
        *GraphSemanticLayoutConfig::UMAP_EPOCHS_RANGE.end()
    );
    assert_eq!(sanitized.semantic_layout.minimum_kmeans_clusters, 3);
    assert_eq!(sanitized.semantic_layout.maximum_louvain_resolution, 2.0);
    assert_eq!(sanitized.timeline_layout.maximum_axis_ticks, 1);
    assert_eq!(sanitized.timeline_layout.minimum_lane_gap_axis_divisor, 1);
    assert_eq!(sanitized.timeline_layout.focus_end_percentile, 1.0);
    assert_eq!(
        sanitized.timeline_layout.hour_granularity_below_span_days,
        90
    );
}
