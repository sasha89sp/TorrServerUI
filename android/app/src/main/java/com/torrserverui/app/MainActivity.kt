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
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Log
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager
import android.widget.Toast
import androidx.core.content.FileProvider
import java.io.File
import java.security.KeyStore
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicReference
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import kotlin.math.ceil

class MainActivity : NativeActivity() {

    companion object {
        private const val TAG = "AsrX"
        private const val KEYSTORE_PROVIDER = "AndroidKeyStore"
        private const val KEY_ALIAS = "TorrServerUI_SecretKey_v1"
        private const val GCM_IV_LEN = 12
        private const val GCM_TAG_BITS = 128
    }

    private val safeTopInsetDp = AtomicInteger(0)
    private val safeBottomInsetDp = AtomicInteger(0)
    private lateinit var musicPlayer: AndroidMusicPlayer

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
                "Не удалось загрузить библиотеку AsrX",
                Log.getStackTraceString(preloadError)
            )
            return
        }

        musicPlayer = AndroidMusicPlayer(applicationContext)
        configureSystemBarsAndInsets()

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
        applyDarkSystemBars()
        window?.decorView?.rootWindowInsets?.let { updateSafeInsets(it) }
    }

    private fun configureSystemBarsAndInsets() {
        applyDarkSystemBars()
        seedFallbackInsetsFromResources()
        val decor = window?.decorView ?: return
        decor.setOnApplyWindowInsetsListener { v, insets ->
            updateSafeInsets(insets)
            v.onApplyWindowInsets(insets)
        }
        decor.rootWindowInsets?.let { updateSafeInsets(it) }
        decor.post {
            decor.rootWindowInsets?.let { updateSafeInsets(it) }
            decor.requestApplyInsets()
        }
    }

    private fun applyDarkSystemBars() {
        val win = window ?: return
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                win.insetsController?.setSystemBarsAppearance(
                    0,
                    WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or
                        WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
                )
            }
            if (Build.VERSION.SDK_INT < 35) {
                win.addFlags(WindowManager.LayoutParams.FLAG_DRAWS_SYSTEM_BAR_BACKGROUNDS)
                @Suppress("DEPRECATION")
                run {
                    win.statusBarColor = Color.parseColor("#1F2229")
                    win.navigationBarColor = Color.parseColor("#1F2229")
                }
            }
        } catch (t: Throwable) {
            Log.w(TAG, "applyDarkSystemBars skipped", t)
        }
    }

    private fun seedFallbackInsetsFromResources() {
        try {
            val density = resources.displayMetrics.density.coerceAtLeast(1f)
            val statusId = resources.getIdentifier("status_bar_height", "dimen", "android")
            if (statusId > 0) {
                val px = resources.getDimensionPixelSize(statusId)
                val dp = ceil(px / density).toInt().coerceIn(0, 96)
                if (dp > 0 && safeTopInsetDp.get() == 0) safeTopInsetDp.set(dp)
            }
            val navId = resources.getIdentifier("navigation_bar_height", "dimen", "android")
            if (navId > 0) {
                val px = resources.getDimensionPixelSize(navId)
                val dp = ceil(px / density).toInt().coerceIn(0, 96)
                if (dp > 0 && safeBottomInsetDp.get() == 0) safeBottomInsetDp.set(dp)
            }
        } catch (_: Throwable) {
        }
    }

    private fun updateSafeInsets(insets: WindowInsets) {
        try {
            val density = resources.displayMetrics.density.coerceAtLeast(1f)
            val (topPx, bottomPx) = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                val bars = insets.getInsets(
                    WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout()
                )
                bars.top to bars.bottom
            } else {
                @Suppress("DEPRECATION")
                (insets.systemWindowInsetTop to insets.systemWindowInsetBottom)
            }
            val topDp = ceil(topPx / density).toInt().coerceIn(0, 96)
            val bottomDp = ceil(bottomPx / density).toInt().coerceIn(0, 96)
            safeTopInsetDp.set(topDp)
            safeBottomInsetDp.set(bottomDp)
        } catch (t: Throwable) {
            Log.w(TAG, "updateSafeInsets failed", t)
        }
    }

    /** Returns top system bar / cutout inset in dp for Edge-to-Edge safe spacing. */
    fun getSafeTopInsetDp(): Int = safeTopInsetDp.get()

    /** Returns bottom navigation bar inset in dp for Edge-to-Edge safe spacing. */
    fun getSafeBottomInsetDp(): Int = safeBottomInsetDp.get()

    /** Returns the APK extracted nativeLibraryDir where bundled executables can run under Android W^X. */
    fun getNativeLibraryDir(): String = applicationInfo?.nativeLibraryDir ?: ""

    /** Returns true when running on Android TV / Google TV (leanback / television UI mode). */
    fun isTelevisionDevice(): Boolean = try {
        val uiMode = getSystemService(Context.UI_MODE_SERVICE) as? UiModeManager
        uiMode?.currentModeType == Configuration.UI_MODE_TYPE_TELEVISION
    } catch (_: Throwable) { false }

    override fun onDestroy() {
        Log.i(TAG, "MainActivity.onDestroy (isFinishing=$isFinishing)")
        if (::musicPlayer.isInitialized) {
            musicPlayer.release()
        }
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

    /** Launches the built-in AndroidX Media3 (ExoPlayer) fullscreen player activity. */
    fun openBuiltinVideoPlayer(url: String, title: String, startSecs: Long): Boolean {
        return try {
            ExoPlayerActivity.markLaunched(url, startSecs)
            val intent = Intent(this, ExoPlayerActivity::class.java).apply {
                putExtra(ExoPlayerActivity.EXTRA_URL, url)
                putExtra(ExoPlayerActivity.EXTRA_TITLE, title)
                putExtra(ExoPlayerActivity.EXTRA_START_SECS, startSecs.coerceAtLeast(0L))
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            startActivity(intent)
            true
        } catch (t: Throwable) {
            ExoPlayerActivity.markInactive()
            Log.w(TAG, "ExoPlayerActivity launch failed, falling back to external intent", t)
            openVideoIntent(url, title)
        }
    }

    /** Returns "active|posMs|durMs|streamUrl" from ExoPlayerActivity for Rust playback position persistence. */
    fun videoGetStatus(): String = ExoPlayerActivity.getPlaybackStatusLine()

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

    /** Opens HTTP/HTTPS links inside the built-in WebViewActivity. */
    fun openInAppUrl(url: String, title: String): Boolean = openInAppUrlWithProxy(url, title, "")

    /** Opens HTTP/HTTPS/.onion links inside WebViewActivity with an optional local HTTP proxy. */
    fun openInAppUrlWithProxy(url: String, title: String, proxyUrl: String): Boolean = try {
        val intent = Intent(this, WebViewActivity::class.java).apply {
            putExtra(WebViewActivity.EXTRA_URL, url)
            putExtra(WebViewActivity.EXTRA_TITLE, title)
            if (proxyUrl.isNotBlank()) putExtra(WebViewActivity.EXTRA_PROXY, proxyUrl.trim())
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        startActivity(intent); true
    } catch (t: Throwable) {
        Log.e(TAG, "Failed to open WebViewActivity", t); false
    }

    /** Launches the Android package installer for a downloaded APK via FileProvider.
     *  Returns 0 = installer opened, 1 = unknown-sources settings opened, -1 = error. */
    fun installApkFromPath(apkPath: String): Int {
        return try {
            val file = File(apkPath)
            if (!file.isFile) {
                Log.e(TAG, "APK file not found: $apkPath")
                return -1
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && !packageManager.canRequestPackageInstalls()) {
                runOnUiThread {
                    Toast.makeText(
                        this,
                        "Разрешите установку обновлений для AsrX и повторите запуск",
                        Toast.LENGTH_LONG
                    ).show()
                }
                val permIntent = Intent(
                    Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                    Uri.parse("package:$packageName")
                ).apply {
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                startActivity(permIntent)
                return 1
            }
            val uri = FileProvider.getUriForFile(this, "$packageName.fileprovider", file)
            val installIntent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, "application/vnd.android.package-archive")
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION)
                putExtra(Intent.EXTRA_NOT_UNKNOWN_SOURCE, true)
            }
            startActivity(installIntent)
            0
        } catch (t: Throwable) {
            Log.e(TAG, "APK install failed", t)
            -1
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
                cm?.setPrimaryClip(ClipData.newPlainText("AsrX", text))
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

    /** Native in-app audio playback controls invoked from Rust via JNI. */
    fun musicPlayUrl(urlOrPath: String, volume: Float): Boolean =
        if (::musicPlayer.isInitialized) musicPlayer.playUrl(urlOrPath, volume) else false
    fun musicPause() { if (::musicPlayer.isInitialized) musicPlayer.pause() }
    fun musicResume() { if (::musicPlayer.isInitialized) musicPlayer.resume() }
    fun musicStop() { if (::musicPlayer.isInitialized) musicPlayer.stop() }
    fun musicSetVolume(volume: Float) { if (::musicPlayer.isInitialized) musicPlayer.setVolume(volume) }
    fun musicSeek(positionMs: Long) { if (::musicPlayer.isInitialized) musicPlayer.seekTo(positionMs) }
    fun musicGetStatus(): String =
        if (::musicPlayer.isInitialized) musicPlayer.getStatusLine() else "0|0|0|"
    fun musicSetMetadata(title: String, artist: String, durationMs: Long) {
        if (::musicPlayer.isInitialized) musicPlayer.setMetadata(title, artist, durationMs)
    }
    fun musicPollAction(): String =
        if (::musicPlayer.isInitialized) musicPlayer.pollMediaAction() else ""

    /** Returns true if active network is Wi-Fi or Ethernet (and unmetered when available). */
    fun isOnUnmeteredWifi(): Boolean = try {
        val cm = getSystemService(Context.CONNECTIVITY_SERVICE) as? android.net.ConnectivityManager
        val net = cm?.activeNetwork
        val caps = if (net != null) cm.getNetworkCapabilities(net) else null
        caps != null && (
            caps.hasTransport(android.net.NetworkCapabilities.TRANSPORT_WIFI) ||
                caps.hasTransport(android.net.NetworkCapabilities.TRANSPORT_ETHERNET)
            ) && caps.hasCapability(android.net.NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
    } catch (_: Throwable) { false }

    fun shareText(title: String, text: String): Boolean = ShareHelper.shareText(this, title, text)
    fun showNotification(title: String, body: String): Boolean = NotificationHelper.show(this, title, body)
    fun startVoiceRecording(outPath: String): Boolean = VoiceRecorderHelper.start(this, outPath)
    fun stopVoiceRecording(): String = VoiceRecorderHelper.stop()
    fun setLauncherIconAlias(aliasName: String): Boolean = LauncherIconHelper.switchAlias(this, aliasName)
}
