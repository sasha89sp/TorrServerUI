package io.asrx.app

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.util.Log
import android.webkit.MimeTypeMap
import androidx.core.content.FileProvider
import org.json.JSONObject
import java.io.BufferedInputStream
import java.io.ByteArrayOutputStream
import java.io.File
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.net.URLDecoder
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Loopback-only HTTP/1.1 bridge on 127.0.0.1:<ephemeral_port> secured with a per-launch
 * 256-bit X-Asrx-Token verified in constant time. Connects Rust backend to Android UI/Services.
 */
object LocalBridgeServer {

    private const val TAG = "AsrX-Bridge"
    private const val MAX_BODY_BYTES = 2 * 1024 * 1024

    private val running = AtomicBoolean(false)
    private val workerPool = Executors.newCachedThreadPool()
    private var acceptThread: Thread? = null
    private var serverSocket: ServerSocket? = null
    private lateinit var appContext: Context
    private var mainActivityProvider: (() -> MainActivity?)? = null

    @Volatile var port: Int = 0
        private set
    @Volatile var token: String = ""
        private set

    fun start(ctx: Context, activityProvider: () -> MainActivity?): Pair<Int, String> {
        appContext = ctx.applicationContext
        mainActivityProvider = activityProvider
        if (running.get() && port > 0 && token.isNotEmpty()) {
            return port to token
        }

        val rnd = ByteArray(32)
        SecureRandom().nextBytes(rnd)
        token = rnd.joinToString("") { "%02x".format(it) }

        val ss = ServerSocket(0, 32, InetAddress.getByName("127.0.0.1"))
        serverSocket = ss
        port = ss.localPort
        running.set(true)

        acceptThread = Thread({
            while (running.get()) {
                try {
                    val client = ss.accept()
                    workerPool.execute { handleClient(client) }
                } catch (t: Throwable) {
                    if (running.get()) Log.w(TAG, "Bridge accept error: ${t.message}")
                    break
                }
            }
        }, "asrx-android-bridge").apply {
            isDaemon = true
            start()
        }

        Log.i(TAG, "LocalBridgeServer listening on 127.0.0.1:$port")
        return port to token
    }

    fun stop() {
        running.set(false)
        try {
            serverSocket?.close()
        } catch (_: Throwable) {
        } finally {
            serverSocket = null
        }
    }

    private fun handleClient(socket: Socket) {
        socket.use { sock ->
            sock.soTimeout = 60_000
            val input = BufferedInputStream(sock.getInputStream())
            val req = readHttpRequest(input) ?: return
            val provided = req.headers["x-asrx-token"].orEmpty()
            val expectedBytes = token.toByteArray(Charsets.UTF_8)
            val providedBytes = provided.toByteArray(Charsets.UTF_8)
            if (expectedBytes.isEmpty() || !MessageDigest.isEqual(providedBytes, expectedBytes)) {
                writeJsonResponse(sock, 401, JSONObject().put("error", "unauthorized"))
                return
            }

            val path = req.target.substringBefore('?')
            val query = parseQuery(req.target.substringAfter('?', ""))
            val bodyJson = if (req.body.isNotEmpty()) {
                try { JSONObject(String(req.body, Charsets.UTF_8)) } catch (_: Throwable) { JSONObject() }
            } else {
                JSONObject()
            }

            val respJson = try {
                route(req.method, path, query, bodyJson)
            } catch (t: Throwable) {
                Log.w(TAG, "Route $path failed: ${t.message}")
                JSONObject().put("ok", false).put("error", t.message ?: t.javaClass.simpleName)
            }
            writeJsonResponse(sock, 200, respJson)
        }
    }

    private fun route(
        method: String,
        path: String,
        query: Map<String, String>,
        body: JSONObject,
    ): JSONObject {
        val ctx = appContext
        return when {
            method == "GET" && path == "/health" -> {
                val info = AndroidToolsRunner.getToolsInfo(ctx)
                info.put("ok", true)
                    .put("vpn_tun_active", AsrxVpnService.isActive.get())
                    .put("vpn_tun_error", AsrxVpnService.lastError.get())
            }

            method == "POST" && path == "/foreground" -> {
                val active = body.optBoolean("active", true)
                val reason = body.optString("reason", "AsrX работает в фоне")
                val title = body.optString("title", "AsrX")
                val ok = AsrxForegroundService.setRunning(ctx, active, reason, title)
                JSONObject().put("ok", ok)
            }

            method == "POST" && path == "/player/open" -> {
                val url = body.optString("url")
                val title = body.optString("title", "")
                val startSecs = body.optLong("start_secs", 0L)
                val external = body.optBoolean("external", false)
                val ok = openVideoPlayer(url, title, startSecs, external)
                JSONObject().put("ok", ok)
            }

            method == "GET" && path == "/player/status" -> {
                val snap = ExoPlayerActivity.getSnapshot()
                JSONObject()
                    .put("active", snap.active)
                    .put("position_ms", snap.positionMs)
                    .put("duration_ms", snap.durationMs)
                    .put("paused", snap.paused)
                    .put("url", snap.url)
            }

            method == "POST" && path == "/player/pause" -> {
                val (ok, paused) = ExoPlayerActivity.togglePause()
                JSONObject().put("ok", ok).put("paused", paused)
            }

            method == "POST" && path == "/vpn/start" -> {
                val socksPort = body.optInt("socks_port", 2080)
                val dns = body.optString("dns", "1.1.1.1")
                val act = mainActivityProvider?.invoke()
                if (act == null) {
                    JSONObject().put("ok", false).put("need_permission", true)
                        .put("active", false).put("error", "MainActivity недоступна")
                } else {
                    val granted = act.ensureVpnPermissionBlocking()
                    if (!granted) {
                        JSONObject().put("ok", false).put("need_permission", true)
                            .put("active", false).put("error", "Пользователь не выдал разрешение на Android VPN")
                    } else {
                        AsrxVpnService.startService(ctx, socksPort, dns)
                        // Brief wait so establish() completes or reports immediate error
                        for (i in 0 until 15) {
                            if (AsrxVpnService.isActive.get() || AsrxVpnService.lastError.get().isNotEmpty()) break
                            Thread.sleep(100)
                        }
                        JSONObject()
                            .put("ok", AsrxVpnService.isActive.get())
                            .put("need_permission", false)
                            .put("active", AsrxVpnService.isActive.get())
                            .put("error", AsrxVpnService.lastError.get())
                    }
                }
            }

            method == "POST" && path == "/vpn/stop" -> {
                AsrxVpnService.stopService(ctx)
                JSONObject().put("ok", true).put("active", false)
            }

            method == "GET" && path == "/vpn/status" -> {
                JSONObject()
                    .put("active", AsrxVpnService.isActive.get())
                    .put("last_error", AsrxVpnService.lastError.get())
            }

            method == "POST" && path == "/browser/open" -> {
                val url = body.optString("url")
                val title = body.optString("title", "")
                val proxy = body.optString("proxy_addr", "")
                val lgPort = body.optInt("libreget_port", 0)
                val cookiesDir = body.optString("cookies_dir", "")
                val ok = openWebView(url, title, proxy, lgPort, cookiesDir)
                JSONObject().put("ok", ok)
            }

            method == "POST" && path == "/browser/clear_cache" -> {
                val act = mainActivityProvider?.invoke()
                if (act != null) WebViewActivity.clearWebViewDataOnUi(act)
                JSONObject().put("ok", act != null)
            }

            method == "POST" && path == "/system/install_apk" -> {
                val apkPath = body.optString("apk_path")
                val act = mainActivityProvider?.invoke()
                if (act == null) {
                    JSONObject().put("code", -1).put("error", "MainActivity недоступна")
                } else {
                    val code = act.installApkFromPath(apkPath)
                    JSONObject().put("code", code).put("error", "")
                }
            }

            method == "POST" && path == "/system/open_path" -> {
                val targetPath = body.optString("path")
                val ok = openPathInAndroid(targetPath)
                JSONObject().put("ok", ok)
            }

            method == "GET" && path == "/tools/info" -> AndroidToolsRunner.getToolsInfo(ctx)

            method == "POST" && path == "/tools/ytdlp/exec" -> {
                val urls = AndroidToolsRunner.jsonArrayToStrings(body.optJSONArray("urls"))
                val args = AndroidToolsRunner.jsonArrayToStrings(body.optJSONArray("args"))
                AndroidToolsRunner.execYtdlpSync(ctx, urls, args)
            }

            method == "POST" && path == "/tools/ytdlp/update" -> {
                val ch = body.optString("channel", "STABLE")
                AndroidToolsRunner.updateYtdlp(ctx, ch)
            }

            method == "POST" && path == "/tools/ytdlp/start" -> {
                val taskId = body.optString("task_id")
                val urls = AndroidToolsRunner.jsonArrayToStrings(body.optJSONArray("urls"))
                val args = AndroidToolsRunner.jsonArrayToStrings(body.optJSONArray("args"))
                AndroidToolsRunner.startYtdlpTask(ctx, taskId, urls, args)
            }

            method == "GET" && path == "/tools/ytdlp/status" -> {
                AndroidToolsRunner.getTaskStatus(query["task_id"].orEmpty())
            }

            method == "POST" && path == "/tools/ytdlp/cancel" -> {
                AndroidToolsRunner.cancelTask(body.optString("task_id"))
            }

            method == "POST" && path == "/tools/gallerydl/exec" -> {
                val urls = AndroidToolsRunner.jsonArrayToStrings(body.optJSONArray("urls"))
                val args = AndroidToolsRunner.jsonArrayToStrings(body.optJSONArray("args"))
                val timeout = body.optLong("timeout_secs", 45L)
                AndroidToolsRunner.execGalleryDlSync(ctx, urls, args, timeout)
            }

            method == "POST" && path == "/tools/gallerydl/start" -> {
                val taskId = body.optString("task_id")
                val urls = AndroidToolsRunner.jsonArrayToStrings(body.optJSONArray("urls"))
                val args = AndroidToolsRunner.jsonArrayToStrings(body.optJSONArray("args"))
                AndroidToolsRunner.startGalleryDlTask(ctx, taskId, urls, args)
            }

            method == "GET" && path == "/tools/gallerydl/status" -> {
                AndroidToolsRunner.getTaskStatus(query["task_id"].orEmpty())
            }

            method == "POST" && path == "/tools/gallerydl/cancel" -> {
                AndroidToolsRunner.cancelTask(body.optString("task_id"))
            }

            else -> JSONObject().put("ok", false).put("error", "unknown_route:$path")
        }
    }

    private fun openVideoPlayer(url: String, title: String, startSecs: Long, external: Boolean): Boolean {
        val ctx = appContext
        if (url.isBlank()) return false
        if (external) {
            return try {
                val intent = Intent(Intent.ACTION_VIEW).apply {
                    setDataAndType(Uri.parse(url), "video/*")
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    if (title.isNotBlank()) {
                        putExtra("title", title)
                        putExtra(Intent.EXTRA_TITLE, title)
                    }
                }
                val chooser = Intent.createChooser(intent, title.ifBlank { "Открыть в плеере" }).apply {
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                ctx.startActivity(chooser)
                true
            } catch (_: Throwable) {
                false
            }
        }
        return try {
            ExoPlayerActivity.markLaunched(url, startSecs)
            val intent = Intent(ctx, ExoPlayerActivity::class.java).apply {
                putExtra(ExoPlayerActivity.EXTRA_URL, url)
                putExtra(ExoPlayerActivity.EXTRA_TITLE, title)
                putExtra(ExoPlayerActivity.EXTRA_START_SECS, startSecs.coerceAtLeast(0L))
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            ctx.startActivity(intent)
            true
        } catch (t: Throwable) {
            ExoPlayerActivity.markInactive()
            Log.w(TAG, "ExoPlayer launch failed", t)
            openVideoPlayer(url, title, startSecs, true)
        }
    }

    private fun openWebView(url: String, title: String, proxy: String, libreGetPort: Int, cookiesDir: String): Boolean {
        val parsed = Uri.parse(url)
        val scheme = parsed.scheme?.lowercase().orEmpty()
        if (scheme != "http" && scheme != "https") return false
        return try {
            val intent = Intent(appContext, WebViewActivity::class.java).apply {
                putExtra(WebViewActivity.EXTRA_URL, url)
                putExtra(WebViewActivity.EXTRA_TITLE, title)
                putExtra(WebViewActivity.EXTRA_PROXY, proxy)
                putExtra(WebViewActivity.EXTRA_LIBREGET_PORT, libreGetPort)
                putExtra(WebViewActivity.EXTRA_COOKIES_DIR, cookiesDir)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            appContext.startActivity(intent)
            true
        } catch (_: Throwable) {
            false
        }
    }

    private fun openPathInAndroid(path: String): Boolean {
        if (path.isBlank()) return false
        val f = File(path)
        return try {
            val target = if (f.isDirectory) {
                val uri = FileProvider.getUriForFile(appContext, "${appContext.packageName}.fileprovider", f)
                Intent(Intent.ACTION_VIEW).apply {
                    setDataAndType(uri, "resource/folder")
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION)
                }
            } else {
                val ext = f.extension.lowercase()
                val mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext) ?: "*/*"
                val uri = FileProvider.getUriForFile(appContext, "${appContext.packageName}.fileprovider", f)
                Intent(Intent.ACTION_VIEW).apply {
                    setDataAndType(uri, mime)
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION)
                }
            }
            appContext.startActivity(Intent.createChooser(target, f.name).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            true
        } catch (_: Throwable) {
            false
        }
    }

    private data class HttpReq(val method: String, val target: String, val headers: Map<String, String>, val body: ByteArray)

    private fun readHttpRequest(input: BufferedInputStream): HttpReq? {
        val headerBuf = ByteArrayOutputStream()
        var state = 0
        while (headerBuf.size() < 32_768) {
            val b = input.read()
            if (b < 0) return null
            headerBuf.write(b)
            state = when (state) {
                0 -> if (b == '\r'.code) 1 else 0
                1 -> if (b == '\n'.code) 2 else if (b == '\r'.code) 1 else 0
                2 -> if (b == '\r'.code) 3 else 0
                3 -> if (b == '\n'.code) 4 else 0
                else -> 0
            }
            if (state == 4) break
        }
        val rawHeaders = String(headerBuf.toByteArray(), Charsets.UTF_8)
        val lines = rawHeaders.split("\r\n")
        if (lines.isEmpty()) return null
        val parts = lines[0].split(" ")
        if (parts.size < 2) return null
        val headers = HashMap<String, String>()
        for (i in 1 until lines.size) {
            val line = lines[i]
            val idx = line.indexOf(':')
            if (idx > 0) {
                headers[line.substring(0, idx).trim().lowercase()] = line.substring(idx + 1).trim()
            }
        }
        val len = (headers["content-length"]?.toIntOrNull() ?: 0).coerceIn(0, MAX_BODY_BYTES)
        val body = ByteArray(len)
        var off = 0
        while (off < len) {
            val read = input.read(body, off, len - off)
            if (read <= 0) break
            off += read
        }
        return HttpReq(parts[0].uppercase(), parts[1], headers, if (off == len) body else body.copyOf(off))
    }

    private fun writeJsonResponse(sock: Socket, status: Int, json: JSONObject) {
        val bytes = json.toString().toByteArray(Charsets.UTF_8)
        val statusText = if (status == 401) "Unauthorized" else "OK"
        val hdr = "HTTP/1.1 $status $statusText\r\n" +
            "Content-Type: application/json; charset=utf-8\r\n" +
            "Content-Length: ${bytes.size}\r\n" +
            "Connection: close\r\n\r\n"
        val out = sock.getOutputStream()
        out.write(hdr.toByteArray(Charsets.UTF_8))
        out.write(bytes)
        out.flush()
    }

    private fun parseQuery(qs: String): Map<String, String> {
        if (qs.isBlank()) return emptyMap()
        val out = HashMap<String, String>()
        for (pair in qs.split('&')) {
            val idx = pair.indexOf('=')
            if (idx > 0) {
                val k = URLDecoder.decode(pair.substring(0, idx), "UTF-8")
                val v = URLDecoder.decode(pair.substring(idx + 1), "UTF-8")
                out[k] = v
            }
        }
        return out
    }
}
