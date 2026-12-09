package com.syllepsis.androidplugin

import android.app.Activity
import androidx.activity.result.ActivityResult
import androidx.activity.result.IntentSenderRequest
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import com.google.android.gms.auth.api.identity.AuthorizationRequest
import com.google.android.gms.auth.api.identity.AuthorizationResult
import com.google.android.gms.auth.api.identity.ClearTokenRequest
import com.google.android.gms.auth.api.identity.Identity
import com.google.android.gms.common.api.ApiException
import com.google.android.gms.common.api.Scope

// Must match the desktop client's scope: drive.file grants are per Cloud project, and this is the
// only Drive scope that avoids restricted-scope review.
private const val DRIVE_FILE_SCOPE = "https://www.googleapis.com/auth/drive.file"

// Error codes the Rust side (google_drive_auth.rs) matches on.
private const val CONSENT_REQUIRED_CODE = "ConsentRequired"
private const val AUTHORIZATION_FAILED_CODE = "AuthorizationFailed"
private const val AUTHORIZATION_CANCELLED_CODE = "AuthorizationCancelled"

@InvokeArg
class AuthorizeArgs {
    var interactive: Boolean = false
}

@InvokeArg
class ClearTokenArgs {
    lateinit var accessToken: String
}

/**
 * Drive authorization through Play Services. Play Services matches the app by package name and
 * signing SHA-1 against the Cloud project's Android OAuth clients, so the APK carries no client
 * ID or secret, and Play Services owns token refresh: there is no refresh token to store.
 */
@TauriPlugin
class GoogleDriveAuthPlugin(private val activity: Activity) : Plugin(activity) {
    private val authorizationClient by lazy { Identity.getAuthorizationClient(activity) }

    private val driveScopes = listOf(Scope(DRIVE_FILE_SCOPE))

    private fun driveAuthorizationRequest(): AuthorizationRequest =
        AuthorizationRequest.Builder().setRequestedScopes(driveScopes).build()

    @Command
    fun authorize(invoke: Invoke) {
        val args = invoke.parseArgs(AuthorizeArgs::class.java)
        authorizationClient.authorize(driveAuthorizationRequest())
            .addOnSuccessListener { result ->
                if (!result.hasResolution()) {
                    resolveWithAccessToken(invoke, result)
                    return@addOnSuccessListener
                }
                // Background callers must never surface UI: they report ConsentRequired and the
                // app shows "Reconnect needed" instead.
                if (!args.interactive) {
                    invoke.reject("Google Drive access needs the user's consent", CONSENT_REQUIRED_CODE)
                    return@addOnSuccessListener
                }
                val pendingIntent = result.pendingIntent
                if (pendingIntent == null) {
                    invoke.reject("Authorization needs consent but returned no consent screen", AUTHORIZATION_FAILED_CODE)
                    return@addOnSuccessListener
                }
                startIntentSenderForResult(
                    invoke,
                    IntentSenderRequest.Builder(pendingIntent.intentSender).build(),
                    "onConsentResult"
                )
            }
            .addOnFailureListener { error ->
                invoke.reject(error.message ?: "Google Drive authorization failed", AUTHORIZATION_FAILED_CODE)
            }
    }

    @ActivityCallback
    private fun onConsentResult(invoke: Invoke, activityResult: ActivityResult) {
        if (activityResult.resultCode != Activity.RESULT_OK) {
            invoke.reject("Google Drive authorization was cancelled", AUTHORIZATION_CANCELLED_CODE)
            return
        }
        try {
            val result = authorizationClient.getAuthorizationResultFromIntent(activityResult.data)
            resolveWithAccessToken(invoke, result)
        } catch (error: ApiException) {
            invoke.reject(error.message ?: "Google Drive authorization failed", AUTHORIZATION_FAILED_CODE)
        }
    }

    private fun resolveWithAccessToken(invoke: Invoke, result: AuthorizationResult) {
        val accessToken = result.accessToken
        if (accessToken.isNullOrEmpty()) {
            invoke.reject("Authorization returned no access token", AUTHORIZATION_FAILED_CODE)
            return
        }
        val response = JSObject()
        response.put("accessToken", accessToken)
        invoke.resolve(response)
    }

    /**
     * Play Services caches access tokens and keeps returning one even after the server revoked
     * it (verified on device, docs/android.md WU0). Rust clears it before an interactive connect,
     * after a revoke, and when Google's tokeninfo endpoint rejects the token after a failed cloud
     * operation (OpenDAL does not surface a 401 as such, so the token is checked directly).
     * Tauri dispatches on the exact Kotlin method name (no case mapping): Rust calls "clearToken".
     */
    @Command
    fun clearToken(invoke: Invoke) {
        val args = invoke.parseArgs(ClearTokenArgs::class.java)
        val request = ClearTokenRequest.builder().setToken(args.accessToken).build()
        authorizationClient.clearToken(request)
            .addOnSuccessListener { invoke.resolve() }
            .addOnFailureListener { error ->
                invoke.reject(error.message ?: "Clearing the Google Drive token failed", AUTHORIZATION_FAILED_CODE)
            }
    }
}
