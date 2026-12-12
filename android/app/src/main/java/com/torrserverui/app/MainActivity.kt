package com.torrserverui.app

import android.Manifest
import android.app.NativeActivity
import android.app.UiModeManager
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Log
import java.security.KeyStore
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

class MainActivity : NativeActivity() {

    companion object {
        private const val TAG = "TorrServerUI"
        private const val KEYSTORE_PROVIDER = "AndroidKeyStore"
        private const val KEY_ALIAS = "TorrServerUI_SecretKey_v1"
        private const val GCM_IV_LEN = 12
        private const val GCM_TAG_BITS = 128
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        Log.i(TAG, "MainActivity.onCreate starting (SDK=${Build.VERSION.SDK_INT}, ABI=${Build.SUPPORTED_ABIS.joinToString(",")})")
        val preloadError = preloadNativeLibraries()
        try {
            super.onCreate(savedInstanceState)
        } catch (t: Throwable) {
            Log.e(TAG, "NativeActivity super.onCreate failed", t)
            val msg = buildString {
                if (preloadError != null) {
                    appendLine("Preload error:")
                    appendLine(Log.getStackTraceString(preloadError))
                    appendLine()
                }
                appendLine("NativeActivity.onCreate error:")
                appendLine(Log.getStackTraceString(t))
            }
            launchStartupErrorScreen("Ошибка загрузки нативного модуля", msg)
            return
        }

        if (preloadError != null) {
            Log.e(TAG, "Native library preload failed", preloadError)
            launchStartupErrorScreen(
                "Не удалось загрузить библиотеку TorrServerUI",
                Log.getStackTraceString(preloadError)
            )
            return
        }

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            window?.decorView?.postDelayed({
                try {
                    if (isFinishing || isDestroyed) return@postDelayed
                    val uiMode = getSystemService(Context.UI_MODE_SERVICE) as? UiModeManager
                    if (uiMode?.currentModeType == Configuration.UI_MODE_TYPE_TELEVISION) {
                        return@postDelayed
                    }
                    if (checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
                        requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 1001)
                    }
                } catch (t: Throwable) {
                    Log.w(TAG, "Deferred POST_NOTIFICATIONS request skipped", t)
                }
            }, 900L)
        }
    }

    override fun onStart() {
        Log.i(TAG, "MainActivity.onStart")
        super.onStart()
    }

    override fun onResume() {
        Log.i(TAG, "MainActivity.onResume")
        super.onResume()
    }

    override fun onDestroy() {
        Log.i(TAG, "MainActivity.onDestroy (isFinishing=$isFinishing)")
        super.onDestroy()
    }

    private fun preloadNativeLibraries(): Throwable? {
        try {
            System.loadLibrary("c++_shared")
            Log.i(TAG, "Loaded libc++_shared.so")
        } catch (_: UnsatisfiedLinkError) {
            // Optional unless Rust library links libc++_shared dynamically.
        } catch (t: Throwable) {
            Log.w(TAG, "Unexpected error checking libc++_shared.so", t)
        }
        return try {
            System.loadLibrary("torrserver_app")
            Log.i(TAG, "Loaded libtorrserver_app.so")
            null
        } catch (t: Throwable) {
            t
        }
    }

    /** Called from Rust JNI when initialization, Slint UI creation, or panic aborts startup. */
    fun showFatalStartupError(title: String, details: String) {
        Log.e(TAG, "Fatal startup error [$title]: $details")
        val latch = CountDownLatch(1)
        runOnUiThread {
            try {
                launchStartupErrorScreen(title, details)
            } finally {
                latch.countDown()
            }
        }
        try {
            latch.await(1500, TimeUnit.MILLISECONDS)
        } catch (_: Throwable) {
        }
    }

    private fun launchStartupErrorScreen(title: String, details: String) {
        try {
            val errIntent = Intent(this, StartupErrorActivity::class.java).apply {
                putExtra(StartupErrorActivity.EXTRA_TITLE, title)
                putExtra(StartupErrorActivity.EXTRA_DETAILS, details)
                addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP)
            }
            startActivity(errIntent)
            finish()
        } catch (t: Throwable) {
            Log.e(TAG, "Failed to open StartupErrorActivity", t)
        }
    }

    /** Launches installed Android video players (Vimu, MX Player, VLC, Nova, Just Player) via ACTION_VIEW. */
    fun openVideoIntent(url: String, title: String): Boolean {
        return try {
            val uri = Uri.parse(url)
            val intent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, "video/*")
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                if (title.isNotBlank()) {
                    putExtra("title", title)
                    putExtra(Intent.EXTRA_TITLE, title)
                    putExtra("name", title)
                }
            }
            val chooser = Intent.createChooser(intent, if (title.isNotBlank()) title else "Открыть в видеоплеере").apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            startActivity(chooser)
            true
        } catch (_: Throwable) {
            false
        }
    }

    /** Opens HTTP/HTTPS links (trailers, tracker topics, MatriX Web UI) in the system browser. */
    fun openBrowserUrl(url: String): Boolean {
        return try {
            val intent = Intent(Intent.ACTION_VIEW, Uri.parse(url)).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            startActivity(intent)
            true
        } catch (_: Throwable) {
            false
        }
    }

    /** Starts or stops the Android Foreground Service keeping TorrServer / downloads alive in background. */
    fun setForegroundService(active: Boolean, reason: String): Boolean {
        return try {
            val svc = Intent(this, TorrServerForegroundService::class.java).apply {
                putExtra(TorrServerForegroundService.EXTRA_REASON, reason)
            }
            if (active) {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    startForegroundService(svc)
                } else {
                    startService(svc)
                }
            } else {
                stopService(svc)
            }
            true
        } catch (_: Throwable) {
            false
        }
    }

    /** Reads plain text from Android ClipboardManager safely from any Rust worker thread. */
    fun getClipboardText(): String {
        val result = AtomicReference("")
        val latch = CountDownLatch(1)
        runOnUiThread {
            try {
                val cm = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                val clip = cm?.primaryClip
                if (clip != null && clip.itemCount > 0) {
                    result.set(clip.getItemAt(0)?.coerceToText(this)?.toString() ?: "")
                }
            } catch (_: Throwable) {
            } finally {
                latch.countDown()
            }
        }
        latch.await(1500, TimeUnit.MILLISECONDS)
        return result.get()
    }

    /** Copies text to Android ClipboardManager safely from any Rust worker thread. */
    fun setClipboardText(text: String): Boolean {
        val ok = AtomicReference(false)
        val latch = CountDownLatch(1)
        runOnUiThread {
            try {
                val cm = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                cm?.setPrimaryClip(ClipData.newPlainText("TorrServerUI", text))
                ok.set(true)
            } catch (_: Throwable) {
            } finally {
                latch.countDown()
            }
        }
        latch.await(1500, TimeUnit.MILLISECONDS)
        return ok.get()
    }

    /** Encrypts secret bundle bytes using Android Keystore AES-256-GCM (IV || ciphertext). */
    fun protectSecret(data: ByteArray): ByteArray? {
        return try {
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.ENCRYPT_MODE, getOrCreateSecretKey())
            val iv = cipher.iv
            val encrypted = cipher.doFinal(data)
            ByteArray(iv.size + encrypted.size).apply {
                System.arraycopy(iv, 0, this, 0, iv.size)
                System.arraycopy(encrypted, 0, this, iv.size, encrypted.size)
            }
        } catch (_: Throwable) {
            null
        }
    }

    /** Decrypts secret bundle bytes previously encrypted with `protectSecret`. */
    fun unprotectSecret(data: ByteArray): ByteArray? {
        return try {
            if (data.size <= GCM_IV_LEN) return null
            val iv = data.copyOfRange(0, GCM_IV_LEN)
            val body = data.copyOfRange(GCM_IV_LEN, data.size)
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.DECRYPT_MODE, getOrCreateSecretKey(), GCMParameterSpec(GCM_TAG_BITS, iv))
            cipher.doFinal(body)
        } catch (_: Throwable) {
            null
        }
    }

    private fun getOrCreateSecretKey(): SecretKey {
        val ks = KeyStore.getInstance(KEYSTORE_PROVIDER).apply { load(null) }
        (ks.getKey(KEY_ALIAS, null) as? SecretKey)?.let { return it }
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE_PROVIDER)
        val spec = KeyGenParameterSpec.Builder(
            KEY_ALIAS,
            KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
        )
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .build()
        gen.init(spec)
        return gen.generateKey()
    }
}
