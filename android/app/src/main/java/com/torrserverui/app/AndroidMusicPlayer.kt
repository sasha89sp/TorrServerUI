package com.torrserverui.app

import android.media.AudioAttributes
import android.media.MediaPlayer
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicReference

/**
 * Thread-safe native Android MediaPlayer wrapper used by AsrX "Моя волна (музыка)".
 * Supports streaming MatriX HTTP URLs and playing saved offline audio files directly.
 * State codes: 0 = Idle, 1 = Loading, 2 = Playing, 3 = Paused, 4 = Ended, 5 = Error.
 */
class AndroidMusicPlayer {
    private val lock = Any()
    private var mp: MediaPlayer? = null
    private val stateCode = AtomicInteger(0)
    private val lastError = AtomicReference("")
    private var currentVolume: Float = 0.85f
    private var preparedDurationMs: Int = 0

    fun playUrl(urlOrPath: String, volume: Float): Boolean {
        synchronized(lock) {
            releaseLocked()
            val target = urlOrPath.trim()
            if (target.isEmpty()) {
                stateCode.set(0)
                return false
            }
            currentVolume = volume.coerceIn(0f, 1f)
            preparedDurationMs = 0
            lastError.set("")
            stateCode.set(1) // Loading

            return try {
                val player = MediaPlayer().apply {
                    setAudioAttributes(
                        AudioAttributes.Builder()
                            .setUsage(AudioAttributes.USAGE_MEDIA)
                            .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                            .build()
                    )
                    setDataSource(target)
                    setVolume(currentVolume, currentVolume)
                    setOnPreparedListener { p ->
                        synchronized(lock) {
                            if (mp !== p) return@synchronized
                            preparedDurationMs = p.duration.coerceAtLeast(0)
                            p.setVolume(currentVolume, currentVolume)
                            p.start()
                            stateCode.set(2) // Playing
                        }
                    }
                    setOnCompletionListener { p ->
                        synchronized(lock) {
                            if (mp !== p) return@synchronized
                            stateCode.set(4) // Ended
                        }
                    }
                    setOnErrorListener { p, what, extra ->
                        synchronized(lock) {
                            if (mp !== p) return@synchronized true
                            lastError.set("Android MediaPlayer error ($what/$extra)")
                            stateCode.set(5) // Error
                        }
                        true
                    }
                    prepareAsync()
                }
                mp = player
                true
            } catch (t: Throwable) {
                lastError.set(t.message ?: "MediaPlayer failed")
                stateCode.set(5)
                releaseLocked()
                false
            }
        }
    }

    fun pause() {
        synchronized(lock) {
            try {
                val p = mp ?: return
                if (p.isPlaying) {
                    p.pause()
                    stateCode.set(3) // Paused
                }
            } catch (_: Throwable) {
            }
        }
    }

    fun resume() {
        synchronized(lock) {
            try {
                val p = mp ?: return
                if (stateCode.get() == 3) {
                    p.start()
                    stateCode.set(2) // Playing
                }
            } catch (_: Throwable) {
            }
        }
    }

    fun stop() {
        synchronized(lock) {
            releaseLocked()
            stateCode.set(0)
            preparedDurationMs = 0
            lastError.set("")
        }
    }

    fun setVolume(volume: Float) {
        synchronized(lock) {
            currentVolume = volume.coerceIn(0f, 1f)
            try {
                mp?.setVolume(currentVolume, currentVolume)
            } catch (_: Throwable) {
            }
        }
    }

    fun seekTo(positionMs: Long) {
        synchronized(lock) {
            val st = stateCode.get()
            if (st != 2 && st != 3) return
            val p = mp ?: return
            try {
                val dur = if (preparedDurationMs > 0) preparedDurationMs.toLong() else p.duration.toLong()
                val target = if (dur > 0L) {
                    positionMs.coerceIn(0L, (dur - 200L).coerceAtLeast(0L))
                } else {
                    positionMs.coerceAtLeast(0L)
                }
                p.seekTo(target.coerceIn(0L, Int.MAX_VALUE.toLong()).toInt())
            } catch (_: Throwable) {
            }
        }
    }

    /** Returns compact pipe-separated status: "stateCode|posMs|durMs|error" for single-JNI polling. */
    fun getStatusLine(): String {
        synchronized(lock) {
            val st = stateCode.get()
            var pos = 0
            var dur = preparedDurationMs
            val p = mp
            if (p != null && (st == 2 || st == 3 || st == 4)) {
                try {
                    pos = p.currentPosition.coerceAtLeast(0)
                    val d = p.duration
                    if (d > 0) dur = d
                } catch (_: Throwable) {
                }
            }
            val err = lastError.get().replace('|', ' ')
            return "$st|$pos|$dur|$err"
        }
    }

    fun release() {
        synchronized(lock) {
            releaseLocked()
            stateCode.set(0)
        }
    }

    private fun releaseLocked() {
        val old = mp
        mp = null
        if (old != null) {
            try {
                old.reset()
            } catch (_: Throwable) {
            }
            try {
                old.release()
            } catch (_: Throwable) {
            }
        }
    }
}
