package com.torrserverui.app

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.MediaMetadata
import android.media.MediaPlayer
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Build
import java.util.concurrent.ConcurrentLinkedQueue
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicReference

/**
 * Thread-safe native Android MediaPlayer wrapper for AsrX "Моя волна (музыка)".
 * Integrates AudioFocus (ducking & transient pause), ACTION_AUDIO_BECOMING_NOISY (headphone unplug),
 * and android.media.session.MediaSession for lockscreen & headset hardware buttons.
 * State codes: 0 = Idle, 1 = Loading, 2 = Playing, 3 = Paused, 4 = Ended, 5 = Error.
 */
class AndroidMusicPlayer(context: Context) {

    companion object {
        @Volatile
        var activeSessionToken: MediaSession.Token? = null
            private set

        @Volatile
        var activeTrackSummary: String = ""
            private set
    }

    private val appContext = context.applicationContext
    private val audioManager = appContext.getSystemService(Context.AUDIO_SERVICE) as? AudioManager
    private val lock = Any()
    private var mp: MediaPlayer? = null
    private val stateCode = AtomicInteger(0)
    private val lastError = AtomicReference("")
    private val pendingActions = ConcurrentLinkedQueue<String>()
    private var currentVolume: Float = 0.85f
    private var preparedDurationMs: Int = 0
    private var pausedByTransientFocus: Boolean = false
    private var noisyReceiverRegistered: Boolean = false
    private var focusRequest: AudioFocusRequest? = null
    private var mediaSession: MediaSession? = null

    private val audioAttrs: AudioAttributes = AudioAttributes.Builder()
        .setUsage(AudioAttributes.USAGE_MEDIA)
        .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
        .build()

    private val focusChangeListener = AudioManager.OnAudioFocusChangeListener { change ->
        when (change) {
            AudioManager.AUDIOFOCUS_LOSS -> {
                pausedByTransientFocus = false
                pause()
            }
            AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> {
                if (stateCode.get() == 2) {
                    pausedByTransientFocus = true
                    pause()
                }
            }
            AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK -> {
                synchronized(lock) {
                    val ducked = (currentVolume * 0.25f).coerceIn(0f, 1f)
                    try {
                        mp?.setVolume(ducked, ducked)
                    } catch (_: Throwable) {
                    }
                }
            }
            AudioManager.AUDIOFOCUS_GAIN -> {
                synchronized(lock) {
                    try {
                        mp?.setVolume(currentVolume, currentVolume)
                    } catch (_: Throwable) {
                    }
                }
                if (pausedByTransientFocus) {
                    pausedByTransientFocus = false
                    resume()
                }
            }
        }
    }

    private val becomingNoisyReceiver = object : BroadcastReceiver() {
        override fun onReceive(ctx: Context?, intent: Intent?) {
            if (intent?.action == AudioManager.ACTION_AUDIO_BECOMING_NOISY) {
                pause()
            }
        }
    }

    init {
        initMediaSession()
    }

    private fun initMediaSession() {
        try {
            val session = MediaSession(appContext, "AsrXMusic")
            session.setCallback(object : MediaSession.Callback() {
                override fun onPlay() {
                    pendingActions.offer("play")
                }

                override fun onPause() {
                    pendingActions.offer("pause")
                }

                override fun onSkipToNext() {
                    pendingActions.offer("next")
                }

                override fun onSkipToPrevious() {
                    pendingActions.offer("prev")
                }

                override fun onStop() {
                    pendingActions.offer("stop")
                }
            })
            session.isActive = true
            mediaSession = session
            activeSessionToken = session.sessionToken
        } catch (_: Throwable) {
        }
    }

    fun setMetadata(title: String, artist: String, durationMs: Long) {
        activeTrackSummary = if (artist.isNotBlank()) "$artist — $title" else title
        try {
            val meta = MediaMetadata.Builder()
                .putString(MediaMetadata.METADATA_KEY_TITLE, title)
                .putString(MediaMetadata.METADATA_KEY_ARTIST, artist)
                .putString(MediaMetadata.METADATA_KEY_ALBUM, "Моя волна — AsrX")
                .apply {
                    if (durationMs > 0L) {
                        putLong(MediaMetadata.METADATA_KEY_DURATION, durationMs)
                    }
                }
                .build()
            mediaSession?.setMetadata(meta)
        } catch (_: Throwable) {
        }
    }

    fun pollMediaAction(): String = pendingActions.poll() ?: ""

    private fun updateMediaSessionPlayback(pbState: Int, posMs: Long) {
        try {
            val actions = PlaybackState.ACTION_PLAY or
                PlaybackState.ACTION_PAUSE or
                PlaybackState.ACTION_PLAY_PAUSE or
                PlaybackState.ACTION_SKIP_TO_NEXT or
                PlaybackState.ACTION_SKIP_TO_PREVIOUS or
                PlaybackState.ACTION_STOP
            val speed = if (pbState == PlaybackState.STATE_PLAYING) 1.0f else 0.0f
            val state = PlaybackState.Builder()
                .setActions(actions)
                .setState(pbState, posMs.coerceAtLeast(0L), speed)
                .build()
            mediaSession?.setPlaybackState(state)
            mediaSession?.isActive = pbState == PlaybackState.STATE_PLAYING || pbState == PlaybackState.STATE_PAUSED
        } catch (_: Throwable) {
        }
    }

    private fun requestFocusAndNoisyReceiver() {
        try {
            val am = audioManager ?: return
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                val req = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
                    .setAudioAttributes(audioAttrs)
                    .setAcceptsDelayedFocusGain(false)
                    .setOnAudioFocusChangeListener(focusChangeListener)
                    .build()
                focusRequest = req
                am.requestAudioFocus(req)
            } else {
                @Suppress("DEPRECATION")
                am.requestAudioFocus(
                    focusChangeListener,
                    AudioManager.STREAM_MUSIC,
                    AudioManager.AUDIOFOCUS_GAIN
                )
            }
        } catch (_: Throwable) {
        }
        if (!noisyReceiverRegistered) {
            try {
                val filter = IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY)
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    appContext.registerReceiver(becomingNoisyReceiver, filter, Context.RECEIVER_NOT_EXPORTED)
                } else {
                    appContext.registerReceiver(becomingNoisyReceiver, filter)
                }
                noisyReceiverRegistered = true
            } catch (_: Throwable) {
            }
        }
    }

    private fun abandonFocusAndNoisyReceiver() {
        try {
            val am = audioManager
            if (am != null) {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    focusRequest?.let { am.abandonAudioFocusRequest(it) }
                } else {
                    @Suppress("DEPRECATION")
                    am.abandonAudioFocus(focusChangeListener)
                }
            }
        } catch (_: Throwable) {
        }
        if (noisyReceiverRegistered) {
            try {
                appContext.unregisterReceiver(becomingNoisyReceiver)
            } catch (_: Throwable) {
            }
            noisyReceiverRegistered = false
        }
    }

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
            pausedByTransientFocus = false
            lastError.set("")
            stateCode.set(1) // Loading
            requestFocusAndNoisyReceiver()

            return try {
                val player = MediaPlayer().apply {
                    setAudioAttributes(audioAttrs)
                    setDataSource(target)
                    setVolume(currentVolume, currentVolume)
                    setOnPreparedListener { p ->
                        synchronized(lock) {
                            if (mp !== p) return@synchronized
                            preparedDurationMs = p.duration.coerceAtLeast(0)
                            p.setVolume(currentVolume, currentVolume)
                            p.start()
                            stateCode.set(2) // Playing
                            updateMediaSessionPlayback(PlaybackState.STATE_PLAYING, 0L)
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
                            updateMediaSessionPlayback(PlaybackState.STATE_STOPPED, 0L)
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
                    val pos = p.currentPosition.coerceAtLeast(0).toLong()
                    p.pause()
                    stateCode.set(3) // Paused
                    updateMediaSessionPlayback(PlaybackState.STATE_PAUSED, pos)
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
                    requestFocusAndNoisyReceiver()
                    p.start()
                    stateCode.set(2) // Playing
                    val pos = p.currentPosition.coerceAtLeast(0).toLong()
                    updateMediaSessionPlayback(PlaybackState.STATE_PLAYING, pos)
                }
            } catch (_: Throwable) {
            }
        }
    }

    fun stop() {
        synchronized(lock) {
            releaseLocked()
            abandonFocusAndNoisyReceiver()
            stateCode.set(0)
            preparedDurationMs = 0
            lastError.set("")
            updateMediaSessionPlayback(PlaybackState.STATE_STOPPED, 0L)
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
            abandonFocusAndNoisyReceiver()
            stateCode.set(0)
            try {
                mediaSession?.isActive = false
                mediaSession?.release()
            } catch (_: Throwable) {
            }
            mediaSession = null
            activeSessionToken = null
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
