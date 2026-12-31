package io.asrx.app

import android.Manifest
import android.app.UiModeManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.net.Uri
import android.net.VpnService
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.system.Os
import android.util.Log
import android.widget.Toast
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.FileProvider
import java.io.File
import java.lang.ref.WeakReference
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import java.util.zip.ZipInputStream

class MainActivity : TauriActivity() {

    companion object {
        private const val TAG = "AsrX-Main"
        @Volatile
        private var activeRef: WeakReference<MainActivity> = WeakReference(null)
    }

    @Volatile
    private var pendingVpnFuture: CompletableFuture<Boolean>? = null

    private val vpnConsentLauncher = registerForActivityResult(
        ActivityResultContracts.StartActivityForResult()
    ) { result ->
        val fut = pendingVpnFuture
        pendingVpnFuture = null
        fut?.complete(result.resultCode == RESULT_OK)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        activeRef = WeakReference(this)

        // Start bridge & export environment BEFORE super.onCreate so Rust setup() sees all paths immediately.
        val (port, token) = LocalBridgeServer.start(applicationContext) { activeRef.get() }
        setEnvSafe("ASRX_ANDROID_BRIDGE", "http://127.0.0.1:$port")
        setEnvSafe("ASRX_ANDROID_BRIDGE_TOKEN", token)
        setEnvSafe("ASRX_NATIVE_LIB_DIR", applicationInfo?.nativeLibraryDir.orEmpty())
        setEnvSafe("ASRX_FILES_DIR", filesDir.absolutePath)
        setEnvSafe("ASRX_NO_BACKUP_DIR", noBackupFilesDir.absolutePath)
        setEnvSafe("ASRX_GALLERYDL_DIR", AndroidToolsRunner.getGalleryDlDir(applicationContext).absolutePath)

        unpackBundledAssetsSyncOrBackground()

        super.onCreate(savedInstanceState)

        Thread({
            AndroidToolsRunner.ensureInitialized(applicationContext)
        }, "asrx-tools-init").start()

        requestNotificationsIfNeeded()
    }

    private fun setEnvSafe(key: String, value: String) {
        if (value.isBlank()) return
        try {
            Os.setenv(key, value, true)
        } catch (t: Throwable) {
            Log.w(TAG, "Os.setenv($key) failed: ${t.message}")
        }
    }

    private fun unpackBundledAssetsSyncOrBackground() {
        // Unpack small Tor GeoIP files synchronously before super.onCreate so Tor sees them on first start.
        try {
            val torDir = File(filesDir, "UserData/tor").apply { mkdirs() }
            for (name in listOf("geoip", "geoip6")) {
                val dst = File(torDir, name)
                if (!dst.isFile || dst.length() < 10_000L) {
                    try {
                        assets.open("data/$name").use { inp ->
                            dst.outputStream().use { out -> inp.copyTo(out) }
                        }
                    } catch (_: Throwable) {
                    }
                }
            }
        } catch (t: Throwable) {
            Log.w(TAG, "GeoIP asset unpack skipped: ${t.message}")
        }

        // Unpack pure-Python gallery-dl zip in background thread
        Thread({
            try {
                val targetDir = AndroidToolsRunner.getGalleryDlDir(applicationContext)
                val marker = File(targetDir, ".asrx_unpacked_v1")
                if (!marker.isFile || !File(targetDir, "gallery_dl/__main__.py").isFile) {
                    targetDir.mkdirs()
                    assets.open("gallerydl.zip").use { raw ->
                        ZipInputStream(raw).use { zis ->
                            val canonRoot = targetDir.canonicalPath
                            var entry = zis.nextEntry
                            while (entry != null) {
                                if (!entry.isDirectory) {
                                    val outFile = File(targetDir, entry.name)
                                    val outCanon = outFile.canonicalPath
                                    if (outCanon.startsWith(canonRoot + File.separator)) {
                                        outFile.parentFile?.mkdirs()
                                        outFile.outputStream().use { os -> zis.copyTo(os) }
                                    }
                                }
                                zis.closeEntry()
                                entry = zis.nextEntry
                            }
                        }
                    }
                    marker.writeText("ok", Charsets.UTF_8)
                    Log.i(TAG, "Unpacked bundled gallery-dl to ${targetDir.absolutePath}")
                }
            } catch (t: Throwable) {
                Log.w(TAG, "gallerydl.zip unpack skipped: ${t.message}")
            }
        }, "asrx-gallerydl-unpack").start()
    }

    private fun requestNotificationsIfNeeded() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
        window?.decorView?.postDelayed({
            try {
                if (isFinishing || isDestroyed) return@postDelayed
                val uiMode = getSystemService(Context.UI_MODE_SERVICE) as? UiModeManager
                if (uiMode?.currentModeType == Configuration.UI_MODE_TYPE_TELEVISION) return@postDelayed
                if (checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
                    requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 1001)
                }
            } catch (_: Throwable) {
            }
        }, 900L)
    }

    fun ensureVpnPermissionBlocking(): Boolean {
        val prep = try {
            VpnService.prepare(this)
        } catch (t: Throwable) {
            Log.w(TAG, "VpnService.prepare failed: ${t.message}")
            return false
        }
        if (prep == null) return true

        val fut = CompletableFuture<Boolean>()
        pendingVpnFuture = fut
        runOnUiThread {
            try {
                vpnConsentLauncher.launch(prep)
            } catch (_: Throwable) {
                pendingVpnFuture = null
                fut.complete(false)
            }
        }
        return try {
            fut.get(45, TimeUnit.SECONDS)
        } catch (_: Throwable) {
            pendingVpnFuture = null
            false
        }
    }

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
                ).apply { addFlags(Intent.FLAG_ACTIVITY_NEW_TASK) }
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

    override fun onDestroy() {
        if (activeRef.get() === this) {
            activeRef.clear()
        }
        if (isFinishing) {
            AsrxVpnService.stopService(applicationContext)
            AsrxForegroundService.setRunning(applicationContext, false, "")
            LocalBridgeServer.stop()
        }
        super.onDestroy()
    }
}
