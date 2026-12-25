package dev.vericode.android.data

import android.content.Context
import android.content.SharedPreferences
import androidx.security.crypto.EncryptedSharedPreferences
import androidx.security.crypto.MasterKey

/**
 * Hardware/Keystore-backed token storage for paired desktop credentials.
 * Raw tokens are isolated from Room SQLite and never written to logs.
 */
class DeviceTokenStore(context: Context) {
    private val prefs: SharedPreferences by lazy {
        val masterKey = MasterKey.Builder(context.applicationContext)
            .setKeyScheme(MasterKey.KeyScheme.AES256_GCM)
            .build()
        EncryptedSharedPreferences.create(
            context.applicationContext,
            PREFS_FILE_NAME,
            masterKey,
            EncryptedSharedPreferences.PrefKeyEncryptionScheme.AES256_SIV,
            EncryptedSharedPreferences.PrefValueEncryptionScheme.AES256_GCM,
        )
    }

    fun saveToken(desktopId: String, rawToken: String) {
        prefs.edit().putString(keyFor(desktopId), rawToken).apply()
    }

    fun getToken(desktopId: String): String? = prefs.getString(keyFor(desktopId), null)

    fun deleteToken(desktopId: String) {
        prefs.edit().remove(keyFor(desktopId)).apply()
    }

    private fun keyFor(desktopId: String): String = "device_token:$desktopId"

    companion object {
        private const val PREFS_FILE_NAME = "vericode_secure_tokens"
    }
}
