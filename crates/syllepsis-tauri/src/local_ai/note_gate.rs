//! Whether background note embedding may run now, and the reason shown when it may not.
//!
//! Inputs are the user's device policy, the device's runtime profile (which can only tighten the
//! policy), the current device conditions and whether the app is in the foreground. Queries are
//! never gated here: a search the user typed always gets its embedding if memory allows.

use super::device_conditions::DeviceConditions;
use super::runtime_profile::EmbeddingRuntimeProfile;
use super::LocalAiDevicePolicy;

pub(super) struct NoteGateInputs<'a> {
    pub policy: &'a LocalAiDevicePolicy,
    pub profile: &'a EmbeddingRuntimeProfile,
    /// `None` when unknown to the caller; the gate then applies only the policy and visibility.
    pub conditions: Option<&'a DeviceConditions>,
    pub app_visible: bool,
    /// Mobile counts an unreported power source as battery (fail closed).
    pub unknown_power_counts_as_battery: bool,
}

fn charging_required(policy: &LocalAiDevicePolicy, profile: &EmbeddingRuntimeProfile) -> bool {
    profile.require_charging || policy.pause_note_embeddings_on_battery
}

/// `None` when note jobs may run; otherwise the user-facing reason they wait.
pub(super) fn note_generation_block_reason(inputs: &NoteGateInputs<'_>) -> Option<String> {
    if !inputs.policy.generate_note_embeddings {
        return Some("Note embedding generation is disabled on this device".into());
    }
    if inputs.profile.pause_while_app_hidden && !inputs.app_visible {
        return Some("Note embedding is paused while the app is in the background".into());
    }
    let conditions = inputs.conditions?;
    if charging_required(inputs.policy, inputs.profile)
        && !conditions.is_charging(inputs.unknown_power_counts_as_battery)
    {
        return Some(if inputs.profile.require_charging {
            "Waiting for a charger: this device embeds notes only while charging".into()
        } else {
            "Note embedding generation is paused while on battery".into()
        });
    }
    if conditions.is_thermally_throttled() {
        return Some("Note embedding is paused while the device is hot".into());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::super::device_conditions::PowerSource;
    use super::*;
    use syllepsis_core::onnx::DeviceMemoryTier;

    fn conditions(power_source: PowerSource) -> DeviceConditions {
        DeviceConditions {
            power_source,
            ..DeviceConditions::unknown()
        }
    }

    fn reason(
        policy: &LocalAiDevicePolicy,
        profile: &EmbeddingRuntimeProfile,
        conditions: &DeviceConditions,
        app_visible: bool,
        mobile: bool,
    ) -> Option<String> {
        note_generation_block_reason(&NoteGateInputs {
            policy,
            profile,
            conditions: Some(conditions),
            app_visible,
            unknown_power_counts_as_battery: mobile,
        })
    }

    fn full() -> EmbeddingRuntimeProfile {
        EmbeddingRuntimeProfile::for_tier(DeviceMemoryTier::Full, false)
    }

    fn constrained_phone() -> EmbeddingRuntimeProfile {
        EmbeddingRuntimeProfile::for_tier(DeviceMemoryTier::Constrained, true)
    }

    fn enabled_policy() -> LocalAiDevicePolicy {
        LocalAiDevicePolicy {
            generate_note_embeddings: true,
            pause_note_embeddings_on_battery: false,
            ..LocalAiDevicePolicy::default()
        }
    }

    #[test]
    fn disabled_generation_blocks_only_background_notes() {
        let policy = LocalAiDevicePolicy {
            generate_note_embeddings: false,
            ..enabled_policy()
        };
        let blocked = reason(&policy, &full(), &conditions(PowerSource::Ac), true, false);
        assert!(blocked.unwrap().contains("disabled"));
    }

    #[test]
    fn battery_policy_is_configurable_on_the_full_tier() {
        let mut policy = LocalAiDevicePolicy {
            pause_note_embeddings_on_battery: true,
            ..enabled_policy()
        };
        let on_battery = conditions(PowerSource::Battery);
        assert!(reason(&policy, &full(), &on_battery, true, false)
            .unwrap()
            .contains("on battery"));
        policy.pause_note_embeddings_on_battery = false;
        assert_eq!(reason(&policy, &full(), &on_battery, true, false), None);
    }

    #[test]
    fn constrained_phone_waits_for_a_charger_even_if_the_policy_allows_battery() {
        let policy = enabled_policy();
        let blocked = reason(
            &policy,
            &constrained_phone(),
            &conditions(PowerSource::Battery),
            true,
            true,
        );
        assert!(blocked.unwrap().contains("charger"));
        assert_eq!(
            reason(
                &policy,
                &constrained_phone(),
                &conditions(PowerSource::Ac),
                true,
                true
            ),
            None
        );
    }

    #[test]
    fn unknown_charging_state_is_not_charging_on_mobile() {
        let blocked = reason(
            &enabled_policy(),
            &constrained_phone(),
            &DeviceConditions::unknown(),
            true,
            true,
        );
        assert!(blocked.unwrap().contains("charger"));
    }

    #[test]
    fn constrained_device_pauses_while_the_app_is_hidden() {
        let blocked = reason(
            &enabled_policy(),
            &constrained_phone(),
            &conditions(PowerSource::Ac),
            false,
            true,
        );
        assert!(blocked.unwrap().contains("background"));
        // The full tier keeps working in the background.
        assert_eq!(
            reason(
                &enabled_policy(),
                &full(),
                &conditions(PowerSource::Ac),
                false,
                false
            ),
            None
        );
    }

    #[test]
    fn a_hot_device_pauses() {
        let hot = DeviceConditions {
            power_source: PowerSource::Ac,
            thermal_status: Some(4),
            ..DeviceConditions::unknown()
        };
        assert!(reason(&enabled_policy(), &full(), &hot, true, true)
            .unwrap()
            .contains("hot"));
    }
}
