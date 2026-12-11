//! What the device is doing right now (power, network, free memory, heat), read through a
//! swappable [`DeviceConditionsSource`] and cached briefly.
//!
//! Desktop reads `pmset` / sysfs and the OS's free-memory figure; Android reads the
//! `DeviceConditionsPlugin` (installed at setup, since it needs the `AppHandle`). Tests inject a
//! fake.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum PowerSource {
    Ac,
    Battery,
    Unknown,
}

/// Android's `THERMAL_STATUS_SEVERE`: from here the OS itself throttles hard, and background
/// inference would only add heat.
const THERMAL_STATUS_SEVERE: i32 = 3;

/// One snapshot. `None` means the platform did not report the value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct DeviceConditions {
    pub power_source: PowerSource,
    pub unmetered_network: Option<bool>,
    pub available_memory_mb: Option<u64>,
    pub power_save_mode: Option<bool>,
    /// Android `PowerManager.THERMAL_STATUS_*` (0 none … 6 shutdown).
    pub thermal_status: Option<i32>,
}

impl DeviceConditions {
    pub fn unknown() -> DeviceConditions {
        DeviceConditions {
            power_source: PowerSource::Unknown,
            unmetered_network: None,
            available_memory_mb: None,
            power_save_mode: None,
            thermal_status: None,
        }
    }

    /// Whether background work that requires charging may run. With `unknown_counts_as_battery`
    /// (mobile) an unreported power source is "not charging": a phone that silently drains while
    /// embedding is worse than a queue that waits for the next charge. Desktop keeps running
    /// when it cannot tell, as it always has.
    pub fn is_charging(&self, unknown_counts_as_battery: bool) -> bool {
        match self.power_source {
            PowerSource::Ac => true,
            PowerSource::Battery => false,
            PowerSource::Unknown => !unknown_counts_as_battery,
        }
    }

    pub fn is_thermally_throttled(&self) -> bool {
        self.thermal_status
            .is_some_and(|status| status >= THERMAL_STATUS_SEVERE)
    }
}

/// Reads the device's current conditions. Implementations may block briefly (a process spawn,
/// a JNI round trip), so callers go through [`DeviceConditionsCache`].
pub trait DeviceConditionsSource: Send + Sync {
    fn read(&self) -> DeviceConditions;
}

/// Desktop: `pmset` on macOS, `/sys/class/power_supply` on Linux, the OS's available memory.
pub struct DesktopDeviceConditionsSource;

impl DeviceConditionsSource for DesktopDeviceConditionsSource {
    fn read(&self) -> DeviceConditions {
        DeviceConditions {
            power_source: detect_desktop_power_source(),
            // Desktop downloads are not network-gated; nothing reads this there.
            unmetered_network: None,
            available_memory_mb: syllepsis_core::onnx::available_physical_memory_mb(),
            power_save_mode: None,
            thermal_status: None,
        }
    }
}

fn detect_desktop_power_source() -> PowerSource {
    #[cfg(target_os = "macos")]
    {
        if let Ok(output) = std::process::Command::new("pmset")
            .args(["-g", "batt"])
            .output()
        {
            let text = String::from_utf8_lossy(&output.stdout);
            if text.contains("AC Power") {
                return PowerSource::Ac;
            }
            if text.contains("Battery Power") {
                return PowerSource::Battery;
            }
        }
    }
    #[cfg(all(target_os = "linux", not(target_os = "android")))]
    {
        if let Ok(entries) = std::fs::read_dir("/sys/class/power_supply") {
            for entry in entries.flatten() {
                if let Ok(online) = std::fs::read_to_string(entry.path().join("online")) {
                    if online.trim() == "1" {
                        return PowerSource::Ac;
                    }
                }
            }
            return PowerSource::Battery;
        }
    }
    PowerSource::Unknown
}

/// Remembers the last snapshot for a fixed lifetime so lane wake-ups and status polls do not each
/// spawn a detection process or cross JNI. [`fresh`](Self::fresh) bypasses it for decisions that
/// need the current value (free memory just before a model load).
pub struct DeviceConditionsCache {
    lifetime: Duration,
    source: Mutex<Arc<dyn DeviceConditionsSource>>,
    last_reading: Mutex<Option<(DeviceConditions, Instant)>>,
}

impl DeviceConditionsCache {
    pub fn new(lifetime: Duration, source: Arc<dyn DeviceConditionsSource>) -> Self {
        DeviceConditionsCache {
            lifetime,
            source: Mutex::new(source),
            last_reading: Mutex::new(None),
        }
    }

    /// Swap the source (Android installs its plugin-backed one at setup) and forget the cached
    /// snapshot, which came from the old source.
    pub fn replace_source(&self, source: Arc<dyn DeviceConditionsSource>) {
        *self
            .source
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = source;
        *self
            .last_reading
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }

    pub fn current(&self) -> DeviceConditions {
        if let Some((reading, read_at)) = self
            .last_reading
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
        {
            if read_at.elapsed() < self.lifetime {
                return reading.clone();
            }
        }
        self.fresh()
    }

    /// Read the source now and refresh the cache. The source lock is released before the read so
    /// a slow read never blocks a source swap.
    pub fn fresh(&self) -> DeviceConditions {
        let source = Arc::clone(
            &self
                .source
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        );
        let reading = source.read();
        *self
            .last_reading
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) =
            Some((reading.clone(), Instant::now()));
        reading
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct CountingSource {
        reads: AtomicUsize,
        power_source: PowerSource,
    }

    impl DeviceConditionsSource for CountingSource {
        fn read(&self) -> DeviceConditions {
            self.reads.fetch_add(1, Ordering::SeqCst);
            DeviceConditions {
                power_source: self.power_source.clone(),
                ..DeviceConditions::unknown()
            }
        }
    }

    fn counting(power_source: PowerSource) -> Arc<CountingSource> {
        Arc::new(CountingSource {
            reads: AtomicUsize::new(0),
            power_source,
        })
    }

    #[test]
    fn unknown_power_fails_closed_only_when_asked() {
        let unknown = DeviceConditions::unknown();
        assert!(
            !unknown.is_charging(true),
            "mobile: unknown is not charging"
        );
        assert!(unknown.is_charging(false), "desktop: unknown keeps running");
        let plugged = DeviceConditions {
            power_source: PowerSource::Ac,
            ..DeviceConditions::unknown()
        };
        assert!(plugged.is_charging(true));
        let on_battery = DeviceConditions {
            power_source: PowerSource::Battery,
            ..DeviceConditions::unknown()
        };
        assert!(!on_battery.is_charging(false));
    }

    #[test]
    fn severe_thermal_status_throttles() {
        let at = |status| DeviceConditions {
            thermal_status: Some(status),
            ..DeviceConditions::unknown()
        };
        assert!(!at(THERMAL_STATUS_SEVERE - 1).is_thermally_throttled());
        assert!(at(THERMAL_STATUS_SEVERE).is_thermally_throttled());
        assert!(!DeviceConditions::unknown().is_thermally_throttled());
    }

    #[test]
    fn cache_reads_once_per_lifetime_and_fresh_always_reads() {
        let source = counting(PowerSource::Ac);
        let cache = DeviceConditionsCache::new(Duration::from_secs(60), source.clone());
        cache.current();
        cache.current();
        assert_eq!(source.reads.load(Ordering::SeqCst), 1);
        cache.fresh();
        assert_eq!(source.reads.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn replacing_the_source_drops_the_cached_reading() {
        let desktop = counting(PowerSource::Ac);
        let cache = DeviceConditionsCache::new(Duration::from_secs(60), desktop);
        assert_eq!(cache.current().power_source, PowerSource::Ac);
        cache.replace_source(counting(PowerSource::Battery));
        assert_eq!(cache.current().power_source, PowerSource::Battery);
    }

    #[test]
    fn desktop_source_reports_free_memory() {
        let reading = DesktopDeviceConditionsSource.read();
        assert!(reading.available_memory_mb.is_some_and(|mb| mb > 0));
    }
}
