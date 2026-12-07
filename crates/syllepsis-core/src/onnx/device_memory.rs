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
    fn availability_keeps_the_llm_on_a_6gb_phone() {
        // A phone sold as 6 GB reports about 5.5 GB.
        let availability = local_model_availability(Some(5_500));
        assert!(availability
            .models
            .iter()
            .all(|model| model.meets_ram_requirement));
    }

    #[test]
    fn this_machine_reports_its_total_ram() {
        // Every target we build for exposes total RAM; a None here would mean the gate is
        // silently failing open on a developer machine.
        assert!(total_physical_memory_mb().is_some_and(|mb| mb > 0));
    }
}
