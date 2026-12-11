//! The Android [`DeviceConditionsSource`]: the `DeviceConditionsPlugin` Kotlin class, installed
//! into the local-AI worker at setup (it needs the `AppHandle`, which the worker predates).

use std::sync::Arc;

use tauri::{AppHandle, Manager};
use tauri_plugin_syllepsis_android::{AndroidDeviceConditions, DeviceConditionsExt};

use crate::local_ai::{DeviceConditions, DeviceConditionsSource, PowerSource};
use crate::state::AppState;

struct AndroidDeviceConditionsSource {
    app: AppHandle,
}

impl DeviceConditionsSource for AndroidDeviceConditionsSource {
    /// Never called from the Android main thread: the plugin command runs there, and the lanes
    /// and status command that read conditions run on workers.
    fn read(&self) -> DeviceConditions {
        match self.app.device_conditions().read() {
            Ok(reading) => device_conditions_from_android(reading),
            Err(error) => {
                // Unknown fails closed for heavy work (see `DeviceConditions::is_charging`).
                tracing::warn!(%error, "device conditions unavailable");
                DeviceConditions::unknown()
            }
        }
    }
}

fn device_conditions_from_android(reading: AndroidDeviceConditions) -> DeviceConditions {
    DeviceConditions {
        power_source: match reading.is_charging {
            Some(true) => PowerSource::Ac,
            Some(false) => PowerSource::Battery,
            None => PowerSource::Unknown,
        },
        unmetered_network: reading.is_unmetered_network,
        available_memory_mb: reading.available_memory_mb,
        power_save_mode: reading.is_power_save_mode,
        thermal_status: reading.thermal_status,
    }
}

pub fn install_android_device_conditions(app: &AppHandle) {
    app.state::<AppState>()
        .local_ai
        .set_device_conditions_source(Arc::new(AndroidDeviceConditionsSource { app: app.clone() }));
}
