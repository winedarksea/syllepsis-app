//! The local-model RAM gate: refuse to download or load a model the device cannot hold.
//!
//! Always compiled (not behind `onnx`): builds without the ONNX runtime (Android) still report
//! device fit to the UI, and the gate is runtime-neutral so a future phone backend (ML Kit GenAI,
//! a bundled embedder) applies the same thresholds from [`ModelManifest::min_ram_mb`].
//!
//! The check itself is pure and takes the device's RAM as an argument; only
//! [`total_physical_memory_mb`] touches the OS. Selection code passes the measured value in
//! production and a fixed one in tests.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::onnx::manifest::{builtin_manifests, ModelKind, ModelManifest};

const BYTES_PER_MEBIBYTE: u64 = 1024 * 1024;

/// Whether this build carries the in-process ONNX runtime. Distinct from the RAM gate: a build
/// without it cannot run any local model regardless of the device.
pub const ONNX_RUNTIME_COMPILED: bool = cfg!(feature = "onnx");

/// Total physical RAM in MiB, or `None` when the OS does not report it. Read once per process:
/// installed RAM does not change while the app runs, and selection calls this on every load.
pub fn total_physical_memory_mb() -> Option<u64> {
    static DEVICE_TOTAL_MEMORY_MB: OnceLock<Option<u64>> = OnceLock::new();
    *DEVICE_TOTAL_MEMORY_MB.get_or_init(|| {
        use sysinfo::{MemoryRefreshKind, System};
        let mut system = System::new();
        system.refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());
        // sysinfo reports 0 where it cannot read the value (e.g. a sandbox hiding /proc/meminfo).
        match system.total_memory() {
            0 => None,
            total_bytes => Some(total_bytes / BYTES_PER_MEBIBYTE),
        }
    })
}

/// Memory the OS could hand out now (free plus reclaimable cache), in MiB; `None` when not
/// reported. Read fresh on every call, unlike the total: it is the input to a just-in-time
/// "is there room to load the model" check.
pub fn available_physical_memory_mb() -> Option<u64> {
    use sysinfo::{MemoryRefreshKind, System};
    let mut system = System::new();
    system.refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());
    match system.available_memory() {
        0 => None,
        available_bytes => Some(available_bytes / BYTES_PER_MEBIBYTE),
    }
}

/// True when a device with `device_total_mb` can hold a model needing `min_ram_mb`. Unknown RAM
/// counts as fitting; see [`check_model_fits_device_memory`] for why.
pub fn device_meets_ram_requirement(min_ram_mb: u32, device_total_mb: Option<u64>) -> bool {
    device_total_mb.is_none_or(|device_mb| device_mb >= u64::from(min_ram_mb))
}

/// Refuse a model whose [`ModelManifest::min_ram_mb`] exceeds the device's RAM, before any
/// download or load I/O. Equal to the threshold passes.
///
/// Unknown RAM (`None`) allows the load with a warning. Fail-open is deliberate: detection works
/// on every target we ship, so `None` means an unusual sandbox rather than a small device, and a
/// fail-closed gate there would silently disable AI on machines that can run it.
pub fn check_model_fits_device_memory(
    manifest: &ModelManifest,
    device_total_mb: Option<u64>,
) -> CoreResult<()> {
    let Some(device_mb) = device_total_mb else {
        tracing::warn!(
            model = %manifest.id,
            required_mb = manifest.min_ram_mb,
            "device RAM unknown; allowing the model without the RAM check"
        );
        return Ok(());
    };
    if device_meets_ram_requirement(manifest.min_ram_mb, Some(device_mb)) {
        return Ok(());
    }
    Err(CoreError::InsufficientDeviceMemory {
        model_id: manifest.id.clone(),
        required_mb: u64::from(manifest.min_ram_mb),
        device_mb,
    })
}

/// How a device's total RAM relates to a model's two floors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum DeviceMemoryTier {
    /// Below [`ModelManifest::min_ram_mb`]: the model is never fetched or loaded.
    Unsupported,
    /// Between the floors: the model runs under the constrained runtime profile.
    Constrained,
    /// At or above [`ModelManifest::full_tier_min_ram_mb`] (or the model has no constrained tier).
    Full,
}

/// The tier of a device with `device_total_mb` for `manifest`. Unknown RAM is `Full`, failing
/// open for the reason given on [`check_model_fits_device_memory`].
pub fn device_memory_tier(
    manifest: &ModelManifest,
    device_total_mb: Option<u64>,
) -> DeviceMemoryTier {
    let Some(device_mb) = device_total_mb else {
        return DeviceMemoryTier::Full;
    };
    if device_mb < u64::from(manifest.min_ram_mb) {
        return DeviceMemoryTier::Unsupported;
    }
    match manifest.full_tier_min_ram_mb {
        Some(full_tier_floor) if device_mb < u64::from(full_tier_floor) => {
            DeviceMemoryTier::Constrained
        }
        _ => DeviceMemoryTier::Full,
    }
}

/// One built-in model's fit on this device, for the Settings and Local AI status views.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct BuiltinModelDeviceFit {
    pub model_id: String,
    pub display_name: String,
    pub kind: ModelKind,
    pub min_ram_mb: u32,
    /// False only when the device's RAM is known and below `min_ram_mb`.
    pub meets_ram_requirement: bool,
    pub memory_tier: DeviceMemoryTier,
}

/// What the UI needs to say why a local model is unavailable: "not included in this build"
/// (`onnx_compiled`) versus "not available on this device" (a model's `meets_ram_requirement`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct LocalModelAvailability {
    /// `None` when the OS does not report it; every model then counts as fitting.
    pub device_total_ram_mb: Option<u64>,
    pub onnx_compiled: bool,
    pub models: Vec<BuiltinModelDeviceFit>,
}

/// Device fit of every built-in model for a device with `device_total_mb` of RAM.
pub fn local_model_availability(device_total_mb: Option<u64>) -> LocalModelAvailability {
    let models = builtin_manifests()
        .into_iter()
        .map(|manifest| BuiltinModelDeviceFit {
            meets_ram_requirement: device_meets_ram_requirement(
                manifest.min_ram_mb,
                device_total_mb,
            ),
            memory_tier: device_memory_tier(&manifest, device_total_mb),
            model_id: manifest.id,
            display_name: manifest.display_name,
            kind: manifest.kind,
            min_ram_mb: manifest.min_ram_mb,
        })
        .collect();
    LocalModelAvailability {
        device_total_ram_mb: device_total_mb,
        onnx_compiled: ONNX_RUNTIME_COMPILED,
        models,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::onnx::manifest::{builtin, BUNDLED_LLM_ID, EMBEDDINGGEMMA_ID};

    fn manifest_needing(min_ram_mb: u32) -> ModelManifest {
        let mut manifest = builtin(EMBEDDINGGEMMA_ID).unwrap();
        manifest.min_ram_mb = min_ram_mb;
        manifest
    }

    #[test]
    fn ram_gate_refuses_a_device_below_the_threshold() {
        let error = check_model_fits_device_memory(&manifest_needing(4_096), Some(4_095))
            .expect_err("a device one MiB short must be refused");
        match error {
            CoreError::InsufficientDeviceMemory {
                model_id,
                required_mb,
                device_mb,
            } => {
                assert_eq!(model_id, EMBEDDINGGEMMA_ID);
                assert_eq!(required_mb, 4_096);
                assert_eq!(device_mb, 4_095);
            }
            other => panic!("expected InsufficientDeviceMemory, got {other:?}"),
        }
    }

    #[test]
    fn ram_gate_passes_a_device_exactly_at_the_threshold() {
        check_model_fits_device_memory(&manifest_needing(4_096), Some(4_096)).unwrap();
    }

    #[test]
    fn ram_gate_passes_a_device_above_the_threshold() {
        check_model_fits_device_memory(&manifest_needing(4_096), Some(16_384)).unwrap();
    }

    #[test]
    fn ram_gate_fails_open_when_device_ram_is_unknown() {
        check_model_fits_device_memory(&manifest_needing(u32::MAX), None).unwrap();
        assert!(device_meets_ram_requirement(u32::MAX, None));
    }

    #[test]
    fn availability_gates_the_llm_but_keeps_the_embedder_on_a_4gb_phone() {
        // A phone sold as 4 GB reports about 3.7 GB.
        let availability = local_model_availability(Some(3_700));
        let fit = |id: &str| {
            availability
                .models
                .iter()
                .find(|model| model.model_id == id)
                .unwrap()
                .meets_ram_requirement
        };
        assert!(fit(EMBEDDINGGEMMA_ID));
        assert!(!fit(BUNDLED_LLM_ID));
        assert_eq!(availability.device_total_ram_mb, Some(3_700));
        assert_eq!(availability.onnx_compiled, cfg!(feature = "onnx"));
    }

    #[test]
    fn embedder_tiers_follow_its_two_floors() {
        let embedder = builtin(EMBEDDINGGEMMA_ID).unwrap();
        let tier = |mb| device_memory_tier(&embedder, Some(mb));
        assert_eq!(tier(2_559), DeviceMemoryTier::Unsupported);
        assert_eq!(tier(2_560), DeviceMemoryTier::Constrained);
        // A phone sold as 4 GB reports about 3.7 GB.
        assert_eq!(tier(3_700), DeviceMemoryTier::Constrained);
        assert_eq!(tier(5_119), DeviceMemoryTier::Constrained);
        assert_eq!(tier(5_120), DeviceMemoryTier::Full);
        assert_eq!(device_memory_tier(&embedder, None), DeviceMemoryTier::Full);
    }

    #[test]
    fn a_model_without_a_constrained_tier_is_full_or_unsupported() {
        let llm = builtin(BUNDLED_LLM_ID).unwrap();
        assert_eq!(
            device_memory_tier(&llm, Some(5_119)),
            DeviceMemoryTier::Unsupported
        );
        assert_eq!(
            device_memory_tier(&llm, Some(5_120)),
            DeviceMemoryTier::Full
        );
    }

    #[test]
    fn availability_reports_the_tier() {
        let availability = local_model_availability(Some(3_700));
        let embedder = availability
            .models
            .iter()
            .find(|model| model.model_id == EMBEDDINGGEMMA_ID)
            .unwrap();
        assert_eq!(embedder.memory_tier, DeviceMemoryTier::Constrained);
    }

    #[test]
    fn availability_keeps_the_llm_on_a_6gb_phone() {
        // A phone sold as 6 GB reports about 5.5 GB.
        let availability = local_model_availability(Some(5_500));
        assert!(availability
            .models
            .iter()
            .all(|model| model.meets_ram_requirement));
    }

    #[test]
    fn this_machine_reports_available_memory_below_its_total() {
        let available = available_physical_memory_mb().expect("available memory is reported");
        assert!(available > 0);
        assert!(available <= total_physical_memory_mb().unwrap());
    }

    #[test]
    fn this_machine_reports_its_total_ram() {
        // Every target we build for exposes total RAM; a None here would mean the gate is
        // silently failing open on a developer machine.
        assert!(total_physical_memory_mb().is_some_and(|mb| mb > 0));
    }
}
