use std::sync::Mutex;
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

fn detect_power_source() -> PowerSource {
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
    #[cfg(target_os = "linux")]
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

/// Remembers the last detected power source for a fixed lifetime so lane wake-ups and status
/// polls do not each spawn a detection process.
pub struct PowerSourceCache {
    lifetime: Duration,
    last_detection: Mutex<Option<(PowerSource, Instant)>>,
}

impl PowerSourceCache {
    pub fn new(lifetime: Duration) -> PowerSourceCache {
        PowerSourceCache {
            lifetime,
            last_detection: Mutex::new(None),
        }
    }

    pub fn current(&self) -> PowerSource {
        let mut last_detection = self
            .last_detection
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((source, detected_at)) = last_detection.as_ref() {
            if detected_at.elapsed() < self.lifetime {
                return source.clone();
            }
        }
        let source = detect_power_source();
        *last_detection = Some((source.clone(), Instant::now()));
        source
    }
}
