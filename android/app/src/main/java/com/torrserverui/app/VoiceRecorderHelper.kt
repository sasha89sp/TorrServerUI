package com.torrserverui.app

import android.Manifest
import android.app.Activity
import android.content.pm.PackageManager
import android.media.MediaRecorder
import android.os.Build
import java.io.File

/**
 * Lightweight microphone recorder for P2P voice notes (AAC/M4A mono 16 kHz, 32 kbps, max 60 s).
 */
object VoiceRecorderHelper {
    private var recorder: MediaRecorder? = null
    private var currentPath: String? = null
    private var startedAtMs: Long = 0L

    fun start(activity: Activity, outPath: String): Boolean {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M &&
            activity.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED
        ) {
            activity.runOnUiThread {
                activity.requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO), 4401)
            }
            return false
        }
        stopInternal()
        return try {
            val file = File(outPath)
            file.parentFile?.mkdirs()
            val mr = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                MediaRecorder(activity)
            } else {
                @Suppress("DEPRECATION")
                MediaRecorder()
            }
            mr.setAudioSource(MediaRecorder.AudioSource.MIC)
            mr.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4)
            mr.setAudioEncoder(MediaRecorder.AudioEncoder.AAC)
            mr.setAudioChannels(1)
            mr.setAudioSamplingRate(16000)
            mr.setAudioEncodingBitRate(32000)
            mr.setMaxDuration(60_000)
            mr.setOutputFile(file.absolutePath)
            mr.prepare()
            mr.start()
            recorder = mr
            currentPath = file.absolutePath
            startedAtMs = System.currentTimeMillis()
            true
        } catch (_: Throwable) {
            stopInternal()
            false
        }
    }

    /** Stops recording and returns `"<duration_secs>|<path>"`, or empty string on error. */
    fun stop(): String {
        val path = currentPath ?: ""
        val elapsedSecs = ((System.currentTimeMillis() - startedAtMs) / 1000L).coerceIn(1L, 60L)
        stopInternal()
        val f = File(path)
        return if (path.isNotEmpty() && f.isFile && f.length() > 256L) {
            "$elapsedSecs|$path"
        } else {
            ""
        }
    }

    private fun stopInternal() {
        try {
            recorder?.stop()
        } catch (_: Throwable) {
        }
        try {
            recorder?.release()
        } catch (_: Throwable) {
        }
        recorder = null
        currentPath = null
        startedAtMs = 0L
    }
}
