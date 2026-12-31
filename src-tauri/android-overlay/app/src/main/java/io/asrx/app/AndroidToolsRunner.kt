package io.asrx.app

import android.content.Context
import android.util.Log
import com.yausername.ffmpeg.FFmpeg
import com.yausername.youtubedl_android.YoutubeDL
import com.yausername.youtubedl_android.YoutubeDLRequest
import org.json.JSONArray
import org.json.JSONObject
import java.io.BufferedReader
import java.io.File
import java.io.InputStreamReader
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong
import java.util.concurrent.atomic.AtomicReference

/**
 * Executes embedded Android yt-dlp (youtubedl-android) and bundled Python gallery-dl
 * with live task progress, cancellation, and library self-update.
 */
object AndroidToolsRunner {

    private const val TAG = "AsrX-Tools"
    private val pool = Executors.newCachedThreadPool()
    private val initialized = AtomicBoolean(false)
    private val ytdlpReady = AtomicBoolean(false)
    private val ffmpegReady = AtomicBoolean(false)
    private val initError = AtomicReference("")

    data class TaskState(
        val taskId: String,
        val kind: String,
        val running: AtomicBoolean = AtomicBoolean(true),
        val done: AtomicBoolean = AtomicBoolean(false),
        val cancelled: AtomicBoolean = AtomicBoolean(false),
        val exitCode: AtomicLong = AtomicLong(-1),
        val progress: AtomicReference<Double> = AtomicReference(0.0),
        val etaSecs: AtomicLong = AtomicLong(-1),
        val lastLine: AtomicReference<String> = AtomicReference(""),
        val outBuf: StringBuilder = StringBuilder(),
        val errBuf: StringBuilder = StringBuilder(),
        var proc: Process? = null,
    )

    private val tasks = ConcurrentHashMap<String, TaskState>()

    fun ensureInitialized(ctx: Context) {
        if (initialized.getAndSet(true)) return
        try {
            YoutubeDL.getInstance().init(ctx.applicationContext)
            ytdlpReady.set(true)
        } catch (t: Throwable) {
            initError.set(t.message ?: t.javaClass.simpleName)
            Log.e(TAG, "YoutubeDL init failed", t)
        }
        try {
            FFmpeg.getInstance().init(ctx.applicationContext)
            ffmpegReady.set(true)
        } catch (t: Throwable) {
            Log.w(TAG, "FFmpeg init failed: ${t.message}")
        }
    }

    fun getGalleryDlDir(ctx: Context): File = File(ctx.filesDir, "UserData/Tools/gallerydl_py")

    fun isGalleryDlReady(ctx: Context): Boolean {
        val dir = getGalleryDlDir(ctx)
        return File(dir, "gallery_dl/__main__.py").isFile && findPythonBinary(ctx) != null
    }

    fun findFfmpegBinary(ctx: Context): String? {
        val f = File(ctx.applicationInfo.nativeLibraryDir, "libffmpeg.so")
        return if (f.isFile) f.absolutePath else null
    }

    fun findPythonBinary(ctx: Context): String? {
        val nativeLib = File(ctx.applicationInfo.nativeLibraryDir, "libpython.so")
        if (nativeLib.isFile) return nativeLib.absolutePath
        val base = File(ctx.noBackupFilesDir, "youtubedl-android/packages/python")
        val cand = File(base, "usr/bin/python3")
        if (cand.isFile) return cand.absolutePath
        val cand2 = File(base, "usr/bin/libpython.so")
        return if (cand2.isFile) cand2.absolutePath else null
    }

    private fun buildPythonEnv(ctx: Context): Map<String, String> {
        val nativeDir = ctx.applicationInfo.nativeLibraryDir
        val pyRoot = File(ctx.noBackupFilesDir, "youtubedl-android/packages/python/usr")
        val pyLib = File(pyRoot, "lib").absolutePath
        val gdDir = getGalleryDlDir(ctx).absolutePath
        val certFile = File(gdDir, "certifi/cacert.pem")
        val map = mutableMapOf(
            "HOME" to ctx.filesDir.absolutePath,
            "PYTHONHOME" to pyRoot.absolutePath,
            "PYTHONPATH" to gdDir,
            "LD_LIBRARY_PATH" to "$nativeDir:$pyLib:${System.getenv("LD_LIBRARY_PATH").orEmpty()}",
            "PYTHONIOENCODING" to "utf-8",
            "TMPDIR" to ctx.cacheDir.absolutePath
        )
        if (certFile.isFile) {
            map["SSL_CERT_FILE"] = certFile.absolutePath
            map["REQUESTS_CA_BUNDLE"] = certFile.absolutePath
        }
        return map
    }

    fun getToolsInfo(ctx: Context): JSONObject {
        ensureInitialized(ctx)
        val ytdlpVer = if (ytdlpReady.get()) {
            try {
                YoutubeDL.getInstance().version(ctx.applicationContext).orEmpty()
            } catch (_: Throwable) {
                ""
            }
        } else ""
        return JSONObject()
            .put("ytdlp_ready", ytdlpReady.get())
            .put("ytdlp_version", ytdlpVer)
            .put("ffmpeg_ready", ffmpegReady.get() || findFfmpegBinary(ctx) != null)
            .put("ffmpeg_path", findFfmpegBinary(ctx).orEmpty())
            .put("gallerydl_ready", isGalleryDlReady(ctx))
            .put("python_path", findPythonBinary(ctx).orEmpty())
            .put("init_error", initError.get())
    }

    private fun buildYtdlpRequest(urls: List<String>, args: List<String>): YoutubeDLRequest {
        val req = if (urls.isNotEmpty()) YoutubeDLRequest(urls) else YoutubeDLRequest(emptyList())
        var i = 0
        while (i < args.size) {
            val arg = args[i]
            if (arg.startsWith("-")) {
                val next = args.getOrNull(i + 1)
                if (next != null && !next.startsWith("-") && expectsValueFlag(arg)) {
                    req.addOption(arg, next)
                    i += 2
                    continue
                }
                req.addOption(arg)
            } else if (urls.isEmpty()) {
                // Fallback if caller passed positional flags/urls without separating urls array
                req.addOption(arg)
            }
            i++
        }
        return req
    }

    private fun expectsValueFlag(flag: String): Boolean = when (flag) {
        "-f", "--format", "-o", "--output", "-P", "--paths", "--proxy", "--cookies",
        "--merge-output-format", "--audio-format", "--audio-quality", "--ffmpeg-location",
        "--concurrent-fragments", "--socket-timeout", "--retries", "--limit-rate",
        "--default-search", "--playlist-items", "--user-agent", "--referer", "--add-header",
        "--match-filter", "--dateafter", "--datebefore", "--sub-langs", "--convert-subs",
        "--remux-video", "--recode-video", "-S", "--format-sort",
        "--trim-filenames", "--encoding", "--print", "--extractor-args", "--extractor-retries" -> true
        else -> false
    }

    fun execYtdlpSync(ctx: Context, urls: List<String>, args: List<String>): JSONObject {
        ensureInitialized(ctx)
        if (!ytdlpReady.get()) {
            return JSONObject().put("ok", false).put("exit_code", -1)
                .put("out", "").put("err", "YoutubeDL не инициализирован: ${initError.get()}")
        }
        return try {
            val req = buildYtdlpRequest(urls, args)
            val resp = YoutubeDL.getInstance().execute(req, null, null)
            JSONObject()
                .put("ok", resp.exitCode == 0)
                .put("exit_code", resp.exitCode)
                .put("out", resp.out.orEmpty())
                .put("err", resp.err.orEmpty())
        } catch (t: Throwable) {
            JSONObject().put("ok", false).put("exit_code", -1)
                .put("out", "").put("err", t.message ?: t.javaClass.simpleName)
        }
    }

    fun updateYtdlp(ctx: Context, channelName: String): JSONObject {
        ensureInitialized(ctx)
        return try {
            val channel = when (channelName.uppercase()) {
                "NIGHTLY" -> YoutubeDL.UpdateChannel.NIGHTLY
                "MASTER" -> YoutubeDL.UpdateChannel.MASTER
                else -> YoutubeDL.UpdateChannel.STABLE
            }
            val status = YoutubeDL.getInstance().updateYoutubeDL(ctx.applicationContext, channel)
            val ver = YoutubeDL.getInstance().version(ctx.applicationContext).orEmpty()
            JSONObject()
                .put("ok", true)
                .put("status", status?.name ?: "DONE")
                .put("version", ver)
                .put("error", "")
        } catch (t: Throwable) {
            JSONObject()
                .put("ok", false)
                .put("status", "ERROR")
                .put("version", "")
                .put("error", t.message ?: t.javaClass.simpleName)
        }
    }

    fun startYtdlpTask(ctx: Context, taskId: String, urls: List<String>, args: List<String>): JSONObject {
        ensureInitialized(ctx)
        val state = TaskState(taskId = taskId, kind = "ytdlp")
        tasks[taskId] = state
        pool.execute {
            try {
                val req = buildYtdlpRequest(urls, args)
                val resp = YoutubeDL.getInstance().execute(req, taskId) { progress, etaInSeconds, line ->
                    state.progress.set(progress.toDouble().coerceAtLeast(0.0))
                    state.etaSecs.set(etaInSeconds)
                    if (!line.isNullOrBlank()) {
                        state.lastLine.set(line)
                        synchronized(state.outBuf) {
                            if (state.outBuf.length > 32_768) {
                                state.outBuf.delete(0, state.outBuf.length - 16_384)
                            }
                            state.outBuf.appendLine(line)
                        }
                    }
                }
                state.exitCode.set(resp.exitCode.toLong())
                if (!resp.out.isNullOrBlank()) {
                    synchronized(state.outBuf) {
                        if (state.outBuf.isEmpty()) state.outBuf.append(resp.out)
                    }
                }
                if (!resp.err.isNullOrBlank()) {
                    synchronized(state.errBuf) { state.errBuf.append(resp.err) }
                }
            } catch (t: Throwable) {
                synchronized(state.errBuf) { state.errBuf.appendLine(t.message ?: t.javaClass.simpleName) }
                state.exitCode.set(-1)
            } finally {
                state.running.set(false)
                state.done.set(true)
            }
        }
        return JSONObject().put("ok", true).put("task_id", taskId)
    }

    fun execGalleryDlSync(ctx: Context, urls: List<String>, args: List<String>, timeoutSecs: Long): JSONObject {
        ensureInitialized(ctx)
        val py = findPythonBinary(ctx)
            ?: return JSONObject().put("ok", false).put("exit_code", -1).put("out", "")
                .put("err", "libpython.so не найден в Android runtime")
        if (!isGalleryDlReady(ctx)) {
            return JSONObject().put("ok", false).put("exit_code", -1).put("out", "")
                .put("err", "gallery-dl ещё не распакован")
        }
        return try {
            val cmd = mutableListOf(py, "-m", "gallery_dl")
            cmd.addAll(args)
            cmd.addAll(urls)
            val pb = ProcessBuilder(cmd).apply {
                directory(ctx.filesDir)
                environment().putAll(buildPythonEnv(ctx))
            }
            val proc = pb.start()
            val out = proc.inputStream.bufferedReader().readText()
            val err = proc.errorStream.bufferedReader().readText()
            val finished = proc.waitFor(timeoutSecs.coerceIn(5L, 300L), TimeUnit.SECONDS)
            if (!finished) {
                proc.destroyForcibly()
                return JSONObject().put("ok", false).put("exit_code", -1).put("out", out)
                    .put("err", "Таймаут выполнения gallery-dl (${timeoutSecs}s)")
            }
            val code = proc.exitValue()
            JSONObject().put("ok", code == 0).put("exit_code", code).put("out", out).put("err", err)
        } catch (t: Throwable) {
            JSONObject().put("ok", false).put("exit_code", -1).put("out", "")
                .put("err", t.message ?: t.javaClass.simpleName)
        }
    }

    fun startGalleryDlTask(ctx: Context, taskId: String, urls: List<String>, args: List<String>): JSONObject {
        ensureInitialized(ctx)
        val py = findPythonBinary(ctx)
            ?: return JSONObject().put("ok", false).put("error", "libpython.so не найден")
        val state = TaskState(taskId = taskId, kind = "gallerydl")
        tasks[taskId] = state
        pool.execute {
            try {
                val cmd = mutableListOf(py, "-m", "gallery_dl")
                cmd.addAll(args)
                cmd.addAll(urls)
                val pb = ProcessBuilder(cmd).apply {
                    directory(ctx.filesDir)
                    redirectErrorStream(true)
                    environment().putAll(buildPythonEnv(ctx))
                }
                val proc = pb.start()
                state.proc = proc
                BufferedReader(InputStreamReader(proc.inputStream)).use { reader ->
                    var line: String?
                    while (reader.readLine().also { line = it } != null) {
                        val txt = line ?: continue
                        state.lastLine.set(txt)
                        synchronized(state.outBuf) {
                            if (state.outBuf.length > 32_768) {
                                state.outBuf.delete(0, state.outBuf.length - 16_384)
                            }
                            state.outBuf.appendLine(txt)
                        }
                    }
                }
                val code = proc.waitFor()
                state.exitCode.set(code.toLong())
            } catch (t: Throwable) {
                synchronized(state.errBuf) { state.errBuf.appendLine(t.message ?: t.javaClass.simpleName) }
                state.exitCode.set(-1)
            } finally {
                state.proc = null
                state.running.set(false)
                state.done.set(true)
            }
        }
        return JSONObject().put("ok", true).put("task_id", taskId)
    }

    fun getTaskStatus(taskId: String): JSONObject {
        val state = tasks[taskId]
            ?: return JSONObject().put("found", false).put("done", true).put("exit_code", -1)
        val outStr = synchronized(state.outBuf) { state.outBuf.toString() }
        val errStr = synchronized(state.errBuf) { state.errBuf.toString() }
        if (state.done.get()) {
            // Keep brief snapshot for one extra poll, clean older finished tasks when size grows
            if (tasks.size > 32) {
                tasks.entries.filter { it.value.done.get() && it.key != taskId }.take(16).forEach { tasks.remove(it.key) }
            }
        }
        return JSONObject()
            .put("found", true)
            .put("running", state.running.get())
            .put("done", state.done.get())
            .put("cancelled", state.cancelled.get())
            .put("exit_code", state.exitCode.get())
            .put("progress", state.progress.get())
            .put("eta_secs", state.etaSecs.get())
            .put("last_line", state.lastLine.get())
            .put("out", outStr)
            .put("err", errStr)
    }

    fun cancelTask(taskId: String): JSONObject {
        val state = tasks[taskId] ?: return JSONObject().put("ok", false)
        state.cancelled.set(true)
        var killed = false
        try {
            if (state.kind == "ytdlp") {
                killed = YoutubeDL.getInstance().destroyProcessById(taskId)
            } else {
                state.proc?.destroyForcibly()
                killed = true
            }
        } catch (_: Throwable) {
        }
        return JSONObject().put("ok", killed)
    }

    fun jsonArrayToStrings(arr: JSONArray?): List<String> {
        if (arr == null) return emptyList()
        val out = ArrayList<String>(arr.length())
        for (i in 0 until arr.length()) {
            out.add(arr.optString(i))
        }
        return out
    }
}
