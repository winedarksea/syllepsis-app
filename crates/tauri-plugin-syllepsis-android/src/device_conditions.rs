//! Rust face of `DeviceConditionsPlugin.kt`: charging, unmetered network, free memory, battery
//! saver and thermal state, read in one call. Every field is optional: Android may not report
//! one, and the app decides how to treat an unknown (it fails closed for heavy work).

use serde::Deserialize;
use tauri::{plugin::PluginHandle, Manager, Runtime};

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AndroidDeviceConditions {
    pub is_charging: Option<bool>,
    pub is_unmetered_network: Option<bool>,
    pub available_memory_mb: Option<u64>,
    pub low_memory_threshold_mb: Option<u64>,
    pub is_low_memory: Option<bool>,
    pub is_low_ram_device: Option<bool>,
    pub is_power_save_mode: Option<bool>,
    /// `PowerManager.THERMAL_STATUS_*`: 0 none … 6 shutdown.
    pub thermal_status: Option<i32>,
}

pub struct DeviceConditionsReader<R: Runtime>(PluginHandle<R>);

impl<R: Runtime> DeviceConditionsReader<R> {
    pub(crate) fn new(handle: PluginHandle<R>) -> Self {
        Self(handle)
    }

    /// Blocks until the Kotlin command resolves. The command runs on the Android main thread, so
    /// calling this from that thread deadlocks: call it from a worker.
    pub fn read(&self) -> Result<AndroidDeviceConditions, String> {
        self.0
            .run_mobile_plugin("getDeviceConditions", ())
            .map_err(|error| format!("read Android device conditions: {error}"))
    }
}

pub trait DeviceConditionsExt<R: Runtime> {
    fn device_conditions(&self) -> &DeviceConditionsReader<R>;
}

impl<R: Runtime, T: Manager<R>> DeviceConditionsExt<R> for T {
    fn device_conditions(&self) -> &DeviceConditionsReader<R> {
        self.state::<DeviceConditionsReader<R>>().inner()
    }
}
