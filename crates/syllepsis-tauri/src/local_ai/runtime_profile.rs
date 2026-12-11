//! How the embedding lane behaves on this device, chosen from the device's memory tier for the
//! embedder (`DeviceMemoryTier`). Operational config, not user policy: the device policy holds
//! what the user chose, and a profile can only tighten it (force charging, unload sooner).
//!
//! The constrained values come from the memory probe recorded in docs/android.md ("Local embedder
//! on small phones"; 4 GB arm64 emulator and Galaxy A03s). Change them there and here together.

use serde::Serialize;
use syllepsis_core::embeddings::EmbeddingDeviceCapability;
use syllepsis_core::onnx::{DeviceMemoryTier, OnnxSessionTuning};

/// Free memory a constrained device must report before the embedder loads. The probe's worst
/// case (a 2048-token full note) peaked about 830 MB above the app's baseline on the emulator
/// and 715 MB on the A03s; the rest is headroom so the load cannot push the WebView into the
/// low-memory killer's reach.
const CONSTRAINED_MIN_AVAILABLE_MEMORY_MB_BEFORE_LOAD: u64 = 1_000;
/// Longest full-note pass a constrained device runs (tokens; see
/// `EmbeddingDeviceCapability::full_note_max_tokens`). It covers the default book budget, so such
/// a device embeds every full note unless a book raises its budget above this; then longer notes
/// get their full-note vector from a bigger device.
const CONSTRAINED_FULL_NOTE_MAX_TOKENS: usize = 2_048;
/// Half of an 8-core budget phone, leaving the rest to the UI. In the probe 4 threads (arena and
/// memory pattern off) peaked lowest on the emulator, and on both devices 2 threads took 1.7x as
/// long while holding no less memory (longer-lived intermediate tensors).
const CONSTRAINED_INTRA_OP_THREADS: usize = 4;
/// How long a constrained device keeps the embedder after a search (seconds; the policy's idle
/// unload still bounds it). On the A03s a load takes about 12 s and a query under 2 s, and
/// searches come in bursts as the user refines them: unloading after each one made every search
/// pay the load. Note jobs still unload at once, and hiding the app or a memory trim unloads.
const CONSTRAINED_QUERY_IDLE_UNLOAD_SECONDS: u64 = 60;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct EmbeddingRuntimeProfile {
    pub tier: DeviceMemoryTier,
    /// Background note embedding waits for a charger, whatever the device policy says.
    pub require_charging: bool,
    /// Upper bound on the policy's idle unload; `Some(0)` unloads as soon as the queue drains.
    pub idle_unload_seconds_cap: Option<u64>,
    /// The same bound when the last job was a search query, which often has a follow-up.
    pub query_idle_unload_seconds_cap: Option<u64>,
    /// A load is deferred (note jobs) or refused (queries) below this much free memory.
    pub min_available_memory_mb_before_load: Option<u64>,
    /// Note jobs pause, and the model unloads, while the app is in the background.
    pub pause_while_app_hidden: bool,
    pub embeds_images: bool,
    pub full_note_max_tokens: Option<usize>,
    #[serde(skip)]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
    pub session_tuning: OnnxSessionTuning,
}

impl EmbeddingRuntimeProfile {
    /// `is_mobile` decides only the charging rule: a 4 GB laptop is constrained in memory but is
    /// usually plugged in, and the user can still choose to pause on battery there.
    pub fn for_tier(tier: DeviceMemoryTier, is_mobile: bool) -> EmbeddingRuntimeProfile {
        match tier {
            DeviceMemoryTier::Constrained => EmbeddingRuntimeProfile {
                tier,
                require_charging: is_mobile,
                idle_unload_seconds_cap: Some(0),
                query_idle_unload_seconds_cap: Some(CONSTRAINED_QUERY_IDLE_UNLOAD_SECONDS),
                min_available_memory_mb_before_load: Some(
                    CONSTRAINED_MIN_AVAILABLE_MEMORY_MB_BEFORE_LOAD,
                ),
                pause_while_app_hidden: true,
                embeds_images: false,
                full_note_max_tokens: Some(CONSTRAINED_FULL_NOTE_MAX_TOKENS),
                session_tuning: OnnxSessionTuning {
                    intra_op_threads: Some(CONSTRAINED_INTRA_OP_THREADS),
                    cpu_arena_enabled: false,
                    memory_pattern_enabled: false,
                },
            },
            // Unsupported never loads (the RAM gate refuses first), so it needs no limits.
            DeviceMemoryTier::Full | DeviceMemoryTier::Unsupported => EmbeddingRuntimeProfile {
                tier,
                require_charging: false,
                idle_unload_seconds_cap: None,
                query_idle_unload_seconds_cap: None,
                min_available_memory_mb_before_load: None,
                pause_while_app_hidden: false,
                embeds_images: true,
                full_note_max_tokens: None,
                session_tuning: OnnxSessionTuning::default(),
            },
        }
    }

    /// This device's profile, from its total RAM against the default embedder's floors.
    pub fn for_this_device() -> EmbeddingRuntimeProfile {
        use syllepsis_core::onnx::{builtin, device_memory_tier, total_physical_memory_mb};
        let tier = builtin(syllepsis_core::onnx::EMBEDDINGGEMMA_ID)
            .map(|manifest| device_memory_tier(&manifest, total_physical_memory_mb()))
            .unwrap_or(DeviceMemoryTier::Full);
        Self::for_tier(tier, cfg!(mobile))
    }

    pub fn capability(&self) -> EmbeddingDeviceCapability {
        EmbeddingDeviceCapability {
            session_tuning: self.session_tuning,
            embed_images: self.embeds_images,
            full_note_max_tokens: self.full_note_max_tokens,
        }
    }

    /// The policy's idle unload, tightened by this profile's cap for the last job's kind.
    pub fn effective_idle_unload_seconds(
        &self,
        policy_idle_unload_seconds: u64,
        last_job_was_query: bool,
    ) -> u64 {
        let cap = if last_job_was_query {
            self.query_idle_unload_seconds_cap
        } else {
            self.idle_unload_seconds_cap
        };
        cap.map_or(policy_idle_unload_seconds, |cap| {
            cap.min(policy_idle_unload_seconds)
        })
    }

    /// Whether `available_memory_mb` leaves room to load the model. Unknown free memory passes:
    /// both platforms report it, so `None` is an odd sandbox, not a full device.
    pub fn has_room_to_load(&self, available_memory_mb: Option<u64>) -> bool {
        match (
            self.min_available_memory_mb_before_load,
            available_memory_mb,
        ) {
            (Some(required), Some(available)) => available >= required,
            _ => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_tier_keeps_desktop_behaviour() {
        let profile = EmbeddingRuntimeProfile::for_tier(DeviceMemoryTier::Full, true);
        assert!(!profile.require_charging);
        assert_eq!(profile.effective_idle_unload_seconds(30, false), 30);
        assert_eq!(profile.effective_idle_unload_seconds(30, true), 30);
        assert!(profile.has_room_to_load(Some(1)));
        assert!(profile.capability().produces_every_part(usize::MAX));
        assert_eq!(profile.session_tuning, OnnxSessionTuning::default());
    }

    #[test]
    fn constrained_phone_requires_charging_and_unloads_at_once_after_note_jobs() {
        let profile = EmbeddingRuntimeProfile::for_tier(DeviceMemoryTier::Constrained, true);
        assert!(profile.require_charging);
        assert_eq!(profile.effective_idle_unload_seconds(30, false), 0);
        assert!(profile.pause_while_app_hidden);
        assert!(!profile.capability().embed_images);
        assert!(!profile.session_tuning.cpu_arena_enabled);
    }

    #[test]
    fn constrained_phone_keeps_the_model_briefly_after_a_search_within_the_policy() {
        let profile = EmbeddingRuntimeProfile::for_tier(DeviceMemoryTier::Constrained, true);
        assert_eq!(
            profile.effective_idle_unload_seconds(600, true),
            CONSTRAINED_QUERY_IDLE_UNLOAD_SECONDS
        );
        assert_eq!(profile.effective_idle_unload_seconds(30, true), 30);
    }

    #[test]
    fn constrained_laptop_does_not_force_charging() {
        let profile = EmbeddingRuntimeProfile::for_tier(DeviceMemoryTier::Constrained, false);
        assert!(!profile.require_charging);
        assert!(profile.pause_while_app_hidden);
    }

    #[test]
    fn free_memory_gate_needs_the_configured_headroom() {
        let profile = EmbeddingRuntimeProfile::for_tier(DeviceMemoryTier::Constrained, true);
        assert!(
            !profile.has_room_to_load(Some(CONSTRAINED_MIN_AVAILABLE_MEMORY_MB_BEFORE_LOAD - 1))
        );
        assert!(profile.has_room_to_load(Some(CONSTRAINED_MIN_AVAILABLE_MEMORY_MB_BEFORE_LOAD)));
        assert!(profile.has_room_to_load(None));
    }
}
