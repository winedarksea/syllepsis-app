package com.syllepsis.androidplugin

import android.app.Activity
import android.app.ActivityManager
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.os.BatteryManager
import android.os.PowerManager
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import org.json.JSONObject

private const val BYTES_PER_MEBIBYTE = 1024L * 1024L

/**
 * One snapshot of the device conditions the local embedder's scheduling depends on: charging,
 * unmetered network, free memory, battery saver and thermal state. Every source used here is
 * readable without a runtime permission (ACCESS_NETWORK_STATE is a normal, install-time one).
 * A value Android does not report is sent as JSON null so the Rust side can fail closed.
 */
@TauriPlugin
class DeviceConditionsPlugin(private val activity: Activity) : Plugin(activity) {
    private val context: Context get() = activity.applicationContext

    /** Tauri dispatches on the exact Kotlin method name: Rust calls "getDeviceConditions". */
    @Command
    fun getDeviceConditions(invoke: Invoke) {
        val response = JSObject()
        response.put("isCharging", isCharging() ?: JSONObject.NULL)
        response.put("isUnmeteredNetwork", isUnmeteredNetwork() ?: JSONObject.NULL)
        val memory = memoryInfo()
        response.put("availableMemoryMb", memory?.availMem?.div(BYTES_PER_MEBIBYTE) ?: JSONObject.NULL)
        response.put("lowMemoryThresholdMb", memory?.threshold?.div(BYTES_PER_MEBIBYTE) ?: JSONObject.NULL)
        response.put("isLowMemory", memory?.lowMemory ?: JSONObject.NULL)
        response.put("isLowRamDevice", activityManager()?.isLowRamDevice ?: JSONObject.NULL)
        val powerManager = context.getSystemService(Context.POWER_SERVICE) as? PowerManager
        response.put("isPowerSaveMode", powerManager?.isPowerSaveMode ?: JSONObject.NULL)
        // minSdk is 31, so getCurrentThermalStatus (API 29) is always present.
        response.put("thermalStatus", powerManager?.currentThermalStatus ?: JSONObject.NULL)
        invoke.resolve(response)
    }

    /**
     * From the sticky ACTION_BATTERY_CHANGED broadcast (registering a null receiver only reads
     * it). `dumpsys battery set ac 1` / `unplug` change what this reports, which the device
     * test relies on.
     */
    private fun isCharging(): Boolean? {
        val batteryStatus: Intent =
            context.registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED)) ?: return null
        val pluggedSource = batteryStatus.getIntExtra(BatteryManager.EXTRA_PLUGGED, -1)
        if (pluggedSource < 0) {
            return null
        }
        return pluggedSource != 0
    }

    private fun isUnmeteredNetwork(): Boolean? {
        val connectivity =
            context.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager ?: return null
        val network = connectivity.activeNetwork ?: return false
        val capabilities = connectivity.getNetworkCapabilities(network) ?: return false
        return capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET) &&
            capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
    }

    private fun activityManager(): ActivityManager? =
        context.getSystemService(Context.ACTIVITY_SERVICE) as? ActivityManager

    private fun memoryInfo(): ActivityManager.MemoryInfo? {
        val manager = activityManager() ?: return null
        val info = ActivityManager.MemoryInfo()
        manager.getMemoryInfo(info)
        return info
    }
}
