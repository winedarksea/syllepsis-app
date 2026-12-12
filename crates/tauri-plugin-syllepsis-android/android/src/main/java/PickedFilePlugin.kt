package com.syllepsis.androidplugin

import android.app.Activity
import android.net.Uri
import android.provider.OpenableColumns
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import org.json.JSONObject

private const val DISPLAY_NAME_FAILED_CODE = "DisplayNameFailed"

@InvokeArg
class GetDisplayNameArgs {
    lateinit var uri: String
}

/**
 * Metadata of a file the user picked. Picker URIs (photo picker, DocumentsUI) carry no file
 * name, so the name the user saw comes from the provider's OpenableColumns.DISPLAY_NAME. The
 * picker's temporary grant on the URI covers this query; no runtime permission is needed.
 */
@TauriPlugin
class PickedFilePlugin(private val activity: Activity) : Plugin(activity) {
    /** Tauri dispatches on the exact Kotlin method name: Rust calls "getDisplayName". */
    @Command
    fun getDisplayName(invoke: Invoke) {
        val args = invoke.parseArgs(GetDisplayNameArgs::class.java)
        try {
            val response = JSObject()
            response.put("displayName", queryDisplayName(Uri.parse(args.uri)) ?: JSONObject.NULL)
            invoke.resolve(response)
        } catch (error: Exception) {
            // SecurityException (no grant), IllegalArgumentException (unknown column/provider)
            // and provider-side failures all mean "no name"; Rust falls back to a neutral one.
            invoke.reject(error.message ?: "Reading the picked file's name failed", DISPLAY_NAME_FAILED_CODE)
        }
    }

    /** Null when the provider has no row or reports no name. */
    private fun queryDisplayName(uri: Uri): String? {
        val projection = arrayOf(OpenableColumns.DISPLAY_NAME)
        activity.contentResolver.query(uri, projection, null, null, null)?.use { cursor ->
            if (!cursor.moveToFirst()) {
                return null
            }
            val columnIndex = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
            if (columnIndex < 0 || cursor.isNull(columnIndex)) {
                return null
            }
            return cursor.getString(columnIndex)
        }
        return null
    }
}
