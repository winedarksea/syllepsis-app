package com.syllepsis.androidplugin

import android.app.Activity
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import java.security.GeneralSecurityException
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import org.json.JSONObject

private const val ANDROID_KEYSTORE_PROVIDER = "AndroidKeyStore"
private const val VAULT_KEY_ALIAS = "syllepsis.secrets.vault.v1"
private const val VAULT_KEY_SIZE_BITS = 256
private const val VAULT_CIPHER_TRANSFORMATION = "AES/GCM/NoPadding"
private const val VAULT_FILE_NAME = "secrets-vault.bin"
private const val VAULT_TEMP_FILE_NAME = "secrets-vault.bin.tmp"
// File layout: [format version byte][IV][ciphertext + GCM tag]. The version byte lets a later
// build change the layout without misreading an old file as corrupt.
private const val VAULT_FORMAT_VERSION: Byte = 1
private const val VAULT_FORMAT_VERSION_LENGTH = 1
private const val GCM_IV_LENGTH_BYTES = 12
private const val GCM_TAG_LENGTH_BITS = 128

// Error codes the Rust side (secure_vault.rs) matches on.
private const val VAULT_UNREADABLE_CODE = "VaultUnreadable"
private const val VAULT_FAILED_CODE = "VaultFailed"

@InvokeArg
class WriteVaultArgs {
    lateinit var contents: String
}

/** Thrown for a vault file that exists but cannot be turned back into plaintext. */
private class VaultUnreadableException(message: String, cause: Throwable? = null) :
    Exception(message, cause)

/**
 * Persists the app's secrets vault (one opaque JSON string from Rust) encrypted with an
 * AndroidKeyStore AES-256-GCM key. The key is non-exportable and needs no user authentication,
 * because background sync reads tokens without the user present. The file lives in
 * noBackupFilesDir so it never reaches cloud backup or device transfer, where it would be
 * undecryptable anyway (the Keystore key does not travel with it).
 */
@TauriPlugin
class SecureVaultPlugin(private val activity: Activity) : Plugin(activity) {
    private fun vaultDirectory(): File = activity.applicationContext.noBackupFilesDir

    private fun vaultFile(): File = File(vaultDirectory(), VAULT_FILE_NAME)

    private fun androidKeyStore(): KeyStore =
        KeyStore.getInstance(ANDROID_KEYSTORE_PROVIDER).apply { load(null) }

    private fun existingVaultKey(): SecretKey? =
        androidKeyStore().getKey(VAULT_KEY_ALIAS, null) as SecretKey?

    private fun generateVaultKey(): SecretKey {
        val keyGenerator =
            KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, ANDROID_KEYSTORE_PROVIDER)
        val keySpec = KeyGenParameterSpec.Builder(
            VAULT_KEY_ALIAS,
            KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
        )
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(VAULT_KEY_SIZE_BITS)
            .build()
        keyGenerator.init(keySpec)
        return keyGenerator.generateKey()
    }

    /** Tauri dispatches on the exact Kotlin method name (no case mapping): Rust calls "readVault". */
    @Command
    fun readVault(invoke: Invoke) {
        try {
            val response = JSObject()
            // JSONObject.put(key, null) would drop the key; NULL serializes as JSON null.
            response.put("contents", readVaultContents() ?: JSONObject.NULL)
            invoke.resolve(response)
        } catch (error: VaultUnreadableException) {
            invoke.reject(error.message, VAULT_UNREADABLE_CODE)
        } catch (error: IOException) {
            invoke.reject(error.message ?: "Reading the secret vault failed", VAULT_FAILED_CODE)
        } catch (error: GeneralSecurityException) {
            // Keystore itself unavailable (not a bad file): retryable, so not "unreadable".
            invoke.reject(error.message ?: "Opening the Android Keystore failed", VAULT_FAILED_CODE)
        }
    }

    /** Null when no vault was ever written. */
    private fun readVaultContents(): String? {
        val file = vaultFile()
        if (!file.exists()) {
            return null
        }
        val stored = file.readBytes()
        // An unrecoverable key is as dead as a missing one: report Unreadable so the Rust side
        // starts empty and the next save re-keys, instead of failing every save forever.
        val key = try {
            existingVaultKey()
        } catch (error: java.security.UnrecoverableKeyException) {
            null
        } ?: throw VaultUnreadableException("The secret vault's Keystore key is missing or unrecoverable")
        val headerLength = VAULT_FORMAT_VERSION_LENGTH + GCM_IV_LENGTH_BYTES
        if (stored.size <= headerLength) {
            throw VaultUnreadableException("The secret vault file is truncated")
        }
        if (stored[0] != VAULT_FORMAT_VERSION) {
            throw VaultUnreadableException("The secret vault file has unknown format ${stored[0]}")
        }
        val iv = stored.copyOfRange(VAULT_FORMAT_VERSION_LENGTH, headerLength)
        try {
            val cipher = Cipher.getInstance(VAULT_CIPHER_TRANSFORMATION)
            cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(GCM_TAG_LENGTH_BITS, iv))
            val plaintext = cipher.doFinal(stored, headerLength, stored.size - headerLength)
            return String(plaintext, Charsets.UTF_8)
        } catch (error: GeneralSecurityException) {
            // Covers KeyPermanentlyInvalidatedException and AEADBadTagException: retrying cannot help.
            throw VaultUnreadableException(
                "The secret vault cannot be decrypted: ${error.javaClass.simpleName}",
                error
            )
        }
    }

    @Command
    fun writeVault(invoke: Invoke) {
        val args = invoke.parseArgs(WriteVaultArgs::class.java)
        try {
            writeVaultContents(args.contents)
            invoke.resolve()
        } catch (error: IOException) {
            invoke.reject(error.message ?: "Writing the secret vault failed", VAULT_FAILED_CODE)
        } catch (error: GeneralSecurityException) {
            invoke.reject(error.message ?: "Encrypting the secret vault failed", VAULT_FAILED_CODE)
        }
    }

    private fun encryptingCipher(): Cipher {
        val cipher = Cipher.getInstance(VAULT_CIPHER_TRANSFORMATION)
        val key = try {
            existingVaultKey()
        } catch (error: java.security.UnrecoverableKeyException) {
            androidKeyStore().deleteEntry(VAULT_KEY_ALIAS)
            null
        } ?: generateVaultKey()
        try {
            cipher.init(Cipher.ENCRYPT_MODE, key)
        } catch (error: KeyPermanentlyInvalidatedException) {
            // The Rust side only writes after a load, which already reported this vault as
            // unreadable (and logged it), so replacing the dead key loses nothing still readable.
            androidKeyStore().deleteEntry(VAULT_KEY_ALIAS)
            cipher.init(Cipher.ENCRYPT_MODE, generateVaultKey())
        }
        return cipher
    }

    private fun writeVaultContents(contents: String) {
        val cipher = encryptingCipher()
        // The Keystore generates the IV (randomized encryption is on by default for its keys).
        val iv = cipher.iv
        if (iv == null || iv.size != GCM_IV_LENGTH_BYTES) {
            throw GeneralSecurityException("Unexpected GCM IV length ${iv?.size}")
        }
        val ciphertext = cipher.doFinal(contents.toByteArray(Charsets.UTF_8))

        // Temp file + fsync + rename in the same directory: a crash mid-write leaves either the
        // old vault or the new one, never a torn file that would read as unreadable.
        val directory = vaultDirectory()
        val temporaryFile = File(directory, VAULT_TEMP_FILE_NAME)
        FileOutputStream(temporaryFile).use { stream ->
            stream.write(byteArrayOf(VAULT_FORMAT_VERSION))
            stream.write(iv)
            stream.write(ciphertext)
            stream.flush()
            stream.fd.sync()
        }
        Files.move(
            temporaryFile.toPath(),
            vaultFile().toPath(),
            StandardCopyOption.ATOMIC_MOVE,
            StandardCopyOption.REPLACE_EXISTING
        )
    }
}
