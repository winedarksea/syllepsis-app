//! Phones fetch the embedding model by themselves: desktop unpacks it from the app bundle
//! (`model_bootstrap`), but an APK cannot carry 350 MB of weights.
//!
//! A download starts only when the device passes the RAM gate, is on an unmetered network, is
//! charging, and has room for the files plus a margin; it pauses between chunks the moment any of
//! those stops holding and resumes from the kept `.part` bytes later. A constrained (text-only)
//! device never fetches the vision encoder. The pure decision is [`provisioning_step`]; the loop
//! around it is [`EmbeddingModelProvisioner`].

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use serde::Serialize;
use syllepsis_core::onnx::{DeviceMemoryTier, ModelCache, ModelManifest};

use crate::local_ai::DeviceConditions;

const BYTES_PER_MEBIBYTE: u64 = 1024 * 1024;
/// Free storage kept beyond the model's own size, so the download never fills the phone.
pub const PROVISIONING_FREE_STORAGE_MARGIN_MB: u64 = 512;
/// How often a waiting provisioner re-checks the device (conditions are cached for 30 s anyway).
const WAITING_RECHECK_INTERVAL: Duration = Duration::from_secs(60);
/// After a failed download, how long before the next automatic attempt.
const FAILED_DOWNLOAD_RETRY_INTERVAL: Duration = Duration::from_secs(30 * 60);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum ModelProvisioningStatus {
    /// This platform installs the model another way (desktop's bundled archive).
    NotApplicable,
    /// The device is below the model's RAM floor.
    NotOnThisDevice,
    Installed,
    /// The user removed the model; it is fetched again only when they ask.
    TurnedOff,
    Waiting {
        reason: String,
    },
    Downloading {
        file_name: String,
        bytes_done: u64,
        bytes_total: u64,
    },
    Failed {
        message: String,
    },
}

/// What the provisioner should do next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProvisioningStep {
    Done(ModelProvisioningStatus),
    Wait(String),
    Download,
}

pub struct ProvisioningInputs<'a> {
    pub tier: DeviceMemoryTier,
    pub model_cached: bool,
    pub auto_download_enabled: bool,
    /// The user pressed Download: the charging requirement is waived (unmetered still applies).
    pub user_requested: bool,
    pub conditions: &'a DeviceConditions,
    pub free_storage_mb: Option<u64>,
    pub missing_model_mb: u64,
}

pub fn provisioning_step(inputs: &ProvisioningInputs<'_>) -> ProvisioningStep {
    if inputs.tier == DeviceMemoryTier::Unsupported {
        return ProvisioningStep::Done(ModelProvisioningStatus::NotOnThisDevice);
    }
    if inputs.model_cached {
        return ProvisioningStep::Done(ModelProvisioningStatus::Installed);
    }
    if !inputs.auto_download_enabled && !inputs.user_requested {
        return ProvisioningStep::Done(ModelProvisioningStatus::TurnedOff);
    }
    if inputs.conditions.unmetered_network != Some(true) {
        return ProvisioningStep::Wait("Waiting for Wi-Fi to download the model".into());
    }
    // Unknown power counts as battery, as for background embedding.
    if !inputs.user_requested && !inputs.conditions.is_charging(true) {
        return ProvisioningStep::Wait("Waiting for a charger to download the model".into());
    }
    let needed_mb = inputs.missing_model_mb + PROVISIONING_FREE_STORAGE_MARGIN_MB;
    if inputs
        .free_storage_mb
        .is_some_and(|free_mb| free_mb < needed_mb)
    {
        return ProvisioningStep::Wait(format!(
            "Not enough free storage to download the model (needs {needed_mb} MB)"
        ));
    }
    ProvisioningStep::Download
}

/// Bytes still to fetch for `manifest` in `cache`, in MiB (rounded up).
pub fn missing_model_mb(cache: &ModelCache, manifest: &ModelManifest) -> u64 {
    let missing_bytes: u64 = cache
        .missing_files(manifest)
        .iter()
        .filter_map(|file| file.size_bytes)
        .sum();
    missing_bytes.div_ceil(BYTES_PER_MEBIBYTE)
}

/// Free space on the filesystem holding `path`, in MiB; `None` when it cannot be read.
pub fn free_storage_mb(path: &Path) -> Option<u64> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
        let mut stats = std::mem::MaybeUninit::<libc::statvfs>::uninit();
        // SAFETY: `c_path` is a valid NUL-terminated string and `stats` is written by the call
        // before it is read; a non-zero return leaves it unread.
        let result = unsafe { libc::statvfs(c_path.as_ptr(), stats.as_mut_ptr()) };
        if result != 0 {
            return None;
        }
        // SAFETY: statvfs returned 0, so it filled `stats`.
        let stats = unsafe { stats.assume_init() };
        #[allow(clippy::unnecessary_cast)] // field widths differ between platforms
        let free_bytes = stats.f_bavail as u64 * stats.f_frsize as u64;
        Some(free_bytes / BYTES_PER_MEBIBYTE)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}

/// Shared between the provisioning thread and the commands that report on it or poke it.
pub struct EmbeddingModelProvisioner {
    status: Mutex<ModelProvisioningStatus>,
    user_requested: Mutex<bool>,
    wake: Condvar,
    wake_flag: Mutex<bool>,
    models_root: Mutex<Option<PathBuf>>,
    /// Held for the whole of a download, so removal can wait for it to pause before deleting
    /// the folder it writes into.
    download_in_progress: Mutex<()>,
}

impl Default for EmbeddingModelProvisioner {
    fn default() -> Self {
        EmbeddingModelProvisioner {
            status: Mutex::new(ModelProvisioningStatus::NotApplicable),
            user_requested: Mutex::new(false),
            wake: Condvar::new(),
            wake_flag: Mutex::new(false),
            models_root: Mutex::new(None),
            download_in_progress: Mutex::new(()),
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl EmbeddingModelProvisioner {
    pub fn status(&self) -> ModelProvisioningStatus {
        lock(&self.status).clone()
    }

    pub fn set_status(&self, status: ModelProvisioningStatus) {
        *lock(&self.status) = status;
    }

    pub fn models_root(&self) -> Option<PathBuf> {
        lock(&self.models_root).clone()
    }

    pub fn set_models_root(&self, models_root: PathBuf) {
        *lock(&self.models_root) = Some(models_root);
    }

    /// The user pressed Download: try now, without waiting for a charger.
    pub fn request_download_now(&self) {
        *lock(&self.user_requested) = true;
        self.wake_up();
    }

    /// Pending until a download finishes or the model is removed, so a press made off Wi-Fi
    /// still skips the charger wait once Wi-Fi returns.
    pub fn user_requested(&self) -> bool {
        *lock(&self.user_requested)
    }

    pub fn clear_user_request(&self) {
        *lock(&self.user_requested) = false;
    }

    /// Re-check now (a setting changed, the model was removed).
    pub fn wake_up(&self) {
        *lock(&self.wake_flag) = true;
        self.wake.notify_all();
    }

    /// Sleep up to `timeout` or until [`Self::wake_up`].
    pub fn sleep(&self, timeout: Duration) {
        let flag = lock(&self.wake_flag);
        let (mut flag, _) = self
            .wake
            .wait_timeout_while(flag, timeout, |woken| !*woken)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *flag = false;
    }

    /// Held by the provisioning thread while it downloads; taken by removal to wait until a
    /// running download has paused.
    pub fn download_guard(&self) -> std::sync::MutexGuard<'_, ()> {
        lock(&self.download_in_progress)
    }

    pub fn waiting_recheck_interval() -> Duration {
        WAITING_RECHECK_INTERVAL
    }

    pub fn failed_download_retry_interval() -> Duration {
        FAILED_DOWNLOAD_RETRY_INTERVAL
    }
}

/// Shared handle stored in app state.
pub type SharedEmbeddingModelProvisioner = Arc<EmbeddingModelProvisioner>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local_ai::PowerSource;

    fn wifi_and_charger() -> DeviceConditions {
        DeviceConditions {
            power_source: PowerSource::Ac,
            unmetered_network: Some(true),
            ..DeviceConditions::unknown()
        }
    }

    fn inputs(conditions: &DeviceConditions) -> ProvisioningInputs<'_> {
        ProvisioningInputs {
            tier: DeviceMemoryTier::Constrained,
            model_cached: false,
            auto_download_enabled: true,
            user_requested: false,
            conditions,
            free_storage_mb: Some(10_000),
            missing_model_mb: 350,
        }
    }

    #[test]
    fn downloads_on_wifi_while_charging_with_room() {
        let conditions = wifi_and_charger();
        assert_eq!(
            provisioning_step(&inputs(&conditions)),
            ProvisioningStep::Download
        );
    }

    #[test]
    fn never_downloads_below_the_ram_floor_or_twice() {
        let conditions = wifi_and_charger();
        let unsupported = ProvisioningInputs {
            tier: DeviceMemoryTier::Unsupported,
            ..inputs(&conditions)
        };
        assert_eq!(
            provisioning_step(&unsupported),
            ProvisioningStep::Done(ModelProvisioningStatus::NotOnThisDevice)
        );
        let cached = ProvisioningInputs {
            model_cached: true,
            ..inputs(&conditions)
        };
        assert_eq!(
            provisioning_step(&cached),
            ProvisioningStep::Done(ModelProvisioningStatus::Installed)
        );
    }

    #[test]
    fn waits_for_wifi_even_when_the_user_asks() {
        let conditions = DeviceConditions {
            unmetered_network: Some(false),
            ..wifi_and_charger()
        };
        let asked = ProvisioningInputs {
            user_requested: true,
            ..inputs(&conditions)
        };
        assert!(
            matches!(provisioning_step(&asked), ProvisioningStep::Wait(reason) if reason.contains("Wi-Fi"))
        );
        let unknown_network = DeviceConditions {
            unmetered_network: None,
            ..wifi_and_charger()
        };
        assert!(matches!(
            provisioning_step(&inputs(&unknown_network)),
            ProvisioningStep::Wait(_)
        ));
    }

    #[test]
    fn waits_for_a_charger_unless_the_user_asks() {
        let conditions = DeviceConditions {
            power_source: PowerSource::Battery,
            ..wifi_and_charger()
        };
        assert!(
            matches!(provisioning_step(&inputs(&conditions)), ProvisioningStep::Wait(reason) if reason.contains("charger"))
        );
        let asked = ProvisioningInputs {
            user_requested: true,
            ..inputs(&conditions)
        };
        assert_eq!(provisioning_step(&asked), ProvisioningStep::Download);
        let unknown_power = DeviceConditions {
            power_source: PowerSource::Unknown,
            ..wifi_and_charger()
        };
        assert!(matches!(
            provisioning_step(&inputs(&unknown_power)),
            ProvisioningStep::Wait(_)
        ));
    }

    #[test]
    fn waits_when_storage_would_drop_below_the_margin() {
        let conditions = wifi_and_charger();
        let tight = ProvisioningInputs {
            free_storage_mb: Some(350 + PROVISIONING_FREE_STORAGE_MARGIN_MB - 1),
            ..inputs(&conditions)
        };
        assert!(
            matches!(provisioning_step(&tight), ProvisioningStep::Wait(reason) if reason.contains("storage"))
        );
        let exact = ProvisioningInputs {
            free_storage_mb: Some(350 + PROVISIONING_FREE_STORAGE_MARGIN_MB),
            ..inputs(&conditions)
        };
        assert_eq!(provisioning_step(&exact), ProvisioningStep::Download);
    }

    #[test]
    fn a_removed_model_stays_removed_until_asked_for() {
        let conditions = wifi_and_charger();
        let off = ProvisioningInputs {
            auto_download_enabled: false,
            ..inputs(&conditions)
        };
        assert_eq!(
            provisioning_step(&off),
            ProvisioningStep::Done(ModelProvisioningStatus::TurnedOff)
        );
        let asked = ProvisioningInputs {
            user_requested: true,
            ..off
        };
        assert_eq!(provisioning_step(&asked), ProvisioningStep::Download);
    }

    #[test]
    fn free_storage_is_readable_here() {
        let directory = tempfile::tempdir().unwrap();
        assert!(free_storage_mb(directory.path()).is_some_and(|mb| mb > 0));
    }

    #[test]
    fn sleep_returns_early_when_woken() {
        let provisioner = Arc::new(EmbeddingModelProvisioner::default());
        let waker = Arc::clone(&provisioner);
        let started = std::time::Instant::now();
        let handle = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            waker.wake_up();
        });
        provisioner.sleep(Duration::from_secs(10));
        handle.join().unwrap();
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
