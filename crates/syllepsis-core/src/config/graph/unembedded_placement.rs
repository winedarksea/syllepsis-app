//! Where a semantic graph layout puts notes that have no fresh vector (normalized 0..1 canvas).

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use crate::config::validation::{require_within, ConfigValidationError};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GraphUnembeddedPlacementConfig {
    /// Distance from the category peers' centre at which an unembedded note is placed. Small
    /// enough to read as "belongs here", large enough not to overlap.
    pub peer_offset: f32,
    /// Lane for unembedded notes with no embedded category peer (left edge, stacked downwards).
    pub no_peer_lane_x: f32,
    pub no_peer_lane_first_y: f32,
    pub no_peer_lane_step_y: f32,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Default for GraphUnembeddedPlacementConfig {
    fn default() -> Self {
        GraphUnembeddedPlacementConfig {
            peer_offset: 0.035,
            no_peer_lane_x: 0.06,
            no_peer_lane_first_y: 0.14,
            no_peer_lane_step_y: 0.055,
            extra: BTreeMap::new(),
        }
    }
}

impl GraphUnembeddedPlacementConfig {
    pub const CANVAS_FRACTION_RANGE: RangeInclusive<f32> = 0.0..=1.0;

    pub fn validate(&self) -> Result<(), ConfigValidationError> {
        for (setting, value) in [
            (
                "graph.unembedded_note_placement.peer_offset",
                self.peer_offset,
            ),
            (
                "graph.unembedded_note_placement.no_peer_lane_x",
                self.no_peer_lane_x,
            ),
            (
                "graph.unembedded_note_placement.no_peer_lane_first_y",
                self.no_peer_lane_first_y,
            ),
            (
                "graph.unembedded_note_placement.no_peer_lane_step_y",
                self.no_peer_lane_step_y,
            ),
        ] {
            require_within(setting, value, &Self::CANVAS_FRACTION_RANGE)?;
        }
        Ok(())
    }
}
