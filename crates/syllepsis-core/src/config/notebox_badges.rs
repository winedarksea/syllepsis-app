//! Notebox badges (`app::notebox_badges`): when a card is marked Orphan, Dusty or Evergreen.
//! A top-level section for the same reason as `overlap`: the settings UI replaces whole sections
//! it knows and would reset keys nested in them.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use super::validation::{require_within, ConfigValidationError, ONE_HUNDRED_YEARS_IN_DAYS};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct NoteboxBadgesConfig {
    /// Off: the Notebox asks for no badges. Opens are still recorded (device-local), so turning
    /// badges back on shows Evergreen from history rather than from zero.
    pub enabled: bool,
    /// A note is Dusty when the later of its last edit and its last open on this device is more
    /// than this many days ago.
    pub dusty_after_days: u32,
    /// A note is Evergreen when opened at least this many times within `evergreen_window_days`.
    pub evergreen_min_opens: u32,
    /// The rolling window Evergreen counts opens in. Opens older than it are pruned from the
    /// device-local history, so widening it counts only opens recorded since.
    pub evergreen_window_days: u32,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Default for NoteboxBadgesConfig {
    fn default() -> Self {
        NoteboxBadgesConfig {
            enabled: true,
            dusty_after_days: 730,
            evergreen_min_opens: 8,
            evergreen_window_days: 30,
            extra: BTreeMap::new(),
        }
    }
}

impl NoteboxBadgesConfig {
    pub const DUSTY_AFTER_DAYS_RANGE: RangeInclusive<u32> = 1..=ONE_HUNDRED_YEARS_IN_DAYS;
    /// The upper bound also caps the opens kept per note: more than this never changes a badge.
    pub const EVERGREEN_MIN_OPENS_RANGE: RangeInclusive<u32> = 1..=1_000;
    pub const EVERGREEN_WINDOW_DAYS_RANGE: RangeInclusive<u32> = 1..=ONE_HUNDRED_YEARS_IN_DAYS;

    pub fn validate(&self) -> Result<(), ConfigValidationError> {
        require_within(
            "notebox_badges.dusty_after_days",
            self.dusty_after_days,
            &Self::DUSTY_AFTER_DAYS_RANGE,
        )?;
        require_within(
            "notebox_badges.evergreen_min_opens",
            self.evergreen_min_opens,
            &Self::EVERGREEN_MIN_OPENS_RANGE,
        )?;
        require_within(
            "notebox_badges.evergreen_window_days",
            self.evergreen_window_days,
            &Self::EVERGREEN_WINDOW_DAYS_RANGE,
        )
    }

    /// `_config.yaml` is not validated on book open, so badges compute from this: a hand-edited
    /// zero or huge value is clamped into range instead of marking every note or overflowing date
    /// arithmetic. A valid config comes back unchanged.
    pub fn sanitized(&self) -> NoteboxBadgesConfig {
        let mut sanitized = self.clone();
        clamp_into(
            &mut sanitized.dusty_after_days,
            &Self::DUSTY_AFTER_DAYS_RANGE,
        );
        clamp_into(
            &mut sanitized.evergreen_min_opens,
            &Self::EVERGREEN_MIN_OPENS_RANGE,
        );
        clamp_into(
            &mut sanitized.evergreen_window_days,
            &Self::EVERGREEN_WINDOW_DAYS_RANGE,
        );
        sanitized
    }
}

fn clamp_into(value: &mut u32, accepted_range: &RangeInclusive<u32>) {
    *value = (*value).clamp(*accepted_range.start(), *accepted_range.end());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitized_clamps_out_of_range_values_and_keeps_valid_ones() {
        let valid = NoteboxBadgesConfig::default();
        assert_eq!(valid.sanitized(), valid);
        assert!(valid.validate().is_ok());

        let hand_edited = NoteboxBadgesConfig {
            dusty_after_days: 0,
            evergreen_min_opens: 0,
            evergreen_window_days: u32::MAX,
            ..NoteboxBadgesConfig::default()
        };
        assert!(hand_edited.validate().is_err());
        let sanitized = hand_edited.sanitized();
        assert_eq!(sanitized.dusty_after_days, 1);
        assert_eq!(sanitized.evergreen_min_opens, 1);
        assert_eq!(sanitized.evergreen_window_days, ONE_HUNDRED_YEARS_IN_DAYS);
        assert!(sanitized.validate().is_ok());
    }

    #[test]
    fn section_parses_from_yaml_with_defaults_for_missing_keys() {
        let parsed: crate::config::Config =
            serde_yaml::from_str("notebox_badges:\n  enabled: false\n  evergreen_min_opens: 3\n")
                .unwrap();
        assert!(!parsed.notebox_badges.enabled);
        assert_eq!(parsed.notebox_badges.evergreen_min_opens, 3);
        assert_eq!(parsed.notebox_badges.dusty_after_days, 730);
        assert_eq!(parsed.notebox_badges.evergreen_window_days, 30);
    }
}
