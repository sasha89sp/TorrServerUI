package io.asrx.app

import android.annotation.SuppressLint
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.media.AudioManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.text.TextUtils
import android.util.Base64
import android.util.Log
import android.util.TypedValue
import android.view.GestureDetector
import android.view.Gravity
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import androidx.annotation.OptIn
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.ui.PlayerView
import java.lang.ref.WeakReference
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong
import java.util.concurrent.atomic.AtomicReference
import kotlin.math.abs
import kotlin.math.roundToInt

/**
 * Built-in fullscreen video & audio player powered by official AndroidX Media3 (ExoPlayer).
 */
class ExoPlayerActivity : Activity() {

    data class Snapshot(
        val active: Boolean,
        val positionMs: Long,
        val durationMs: Long,
        val paused: Boolean,
        val url: String,
    )

    companion object {
        private const val TAG = "AsrX-ExoPlayer"
        const val EXTRA_URL = "extra_url"
        const val EXTRA_TITLE = "extra_title"
        const val EXTRA_START_SECS = "extra_start_secs"

        private val activeFlag = AtomicBoolean(false)
        private val pausedFlag = AtomicBoolean(false)
        private val posMsAtomic = AtomicLong(0L)
        private val durMsAtomic = AtomicLong(0L)
        private val urlAtomic = AtomicReference("")
        private var currentActivity = WeakReference<ExoPlayerActivity>(null)

        fun markLaunched(url: String, startSecs: Long) {
            activeFlag.set(true)
            pausedFlag.set(false)
            posMsAtomic.set(startSecs.coerceAtLeast(0L) * 1000L)
            durMsAtomic.set(0L)
            urlAtomic.set(url)
        }

        fun markInactive() {
            activeFlag.set(false)
            pausedFlag.set(false)
            posMsAtomic.set(0L)
            durMsAtomic.set(0L)
            urlAtomic.set("")
        }

        fun getSnapshot(): Snapshot = Snapshot(
            active = activeFlag.get(),
            positionMs = posMsAtomic.get(),
            durationMs = durMsAtomic.get(),
            paused = pausedFlag.get(),
            url = urlAtomic.get()
        )

        fun togglePause(): Pair<Boolean, Boolean> {
            val act = currentActivity.get() ?: return (false to pausedFlag.get())
            if (act.isFinishing || act.isDestroyed) return (false to pausedFlag.get())
            val latch = CountDownLatch(1)
            val resultOk = AtomicBoolean(false)
            act.runOnUiThread {
                try {
                    val exo = act.player
                    if (exo != null) {
                        if (exo.isPlaying) {
                            exo.pause()
                            pausedFlag.set(true)
                        } else {
                            exo.play()
                            pausedFlag.set(false)
                        }
                        act.updatePlaybackSnapshot(active = true)
                        resultOk.set(true)
                    }
                } catch (_: Throwable) {
                } finally {
                    latch.countDown()
                }
            }
            try {
                latch.await(1500, TimeUnit.MILLISECONDS)
            } catch (_: Throwable) {
            }
            return (resultOk.get() to pausedFlag.get())
        }
    }

    private var player: ExoPlayer? = null
    private var playerView: PlayerView? = null
    private var topBar: LinearLayout? = null
    private var gestureBadge: TextView? = null
    private var errorOverlay: LinearLayout? = null
    private var errorText: TextView? = null
    private var streamUrl: String = ""
    private var mediaTitle: String = ""
    private var resumeMs: Long = 0L
    private var isDraggingAdjust = false
    private var adjustRightSide = false
    private var startBrightness = 0.5f
    private var startVolume = 0
    private var maxVolume = 15
    private val statusHandler = Handler(Looper.getMainLooper())

    private val hideBadgeRunnable = Runnable {
        gestureBadge?.visibility = View.GONE
    }

    private val statusTickRunnable = object : Runnable {
        override fun run() {
            if (!isFinishing && !isDestroyed) {
                updatePlaybackSnapshot(active = true)
                statusHandler.postDelayed(this, 1000L)
            }
        }
    }

    @OptIn(UnstableApi::class)
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        currentActivity = WeakReference(this)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)

        streamUrl = intent?.getStringExtra(EXTRA_URL)?.trim().orEmpty()
        mediaTitle = intent?.getStringExtra(EXTRA_TITLE)?.trim().orEmpty()
        resumeMs = (intent?.getLongExtra(EXTRA_START_SECS, 0L) ?: 0L).coerceAtLeast(0L) * 1000L

        if (streamUrl.isBlank()) {
            markInactive()
            finish()
            return
        }

        val audioManager = getSystemService(Context.AUDIO_SERVICE) as? AudioManager
        maxVolume = (audioManager?.getStreamMaxVolume(AudioManager.STREAM_MUSIC) ?: 15).coerceAtLeast(1)

        val dp = resources.displayMetrics.density
        val root = FrameLayout(this).apply { setBackgroundColor(Color.BLACK) }

        val pv = PlayerView(this).apply {
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
            setBackgroundColor(Color.BLACK)
            useController = true
            setShowSubtitleButton(true)
            setShowBuffering(PlayerView.SHOW_BUFFERING_WHEN_PLAYING)
            setShowNextButton(false)
            setShowPreviousButton(false)
            controllerShowTimeoutMs = 3500
            setControllerVisibilityListener(PlayerView.ControllerVisibilityListener { vis ->
                topBar?.visibility = vis
            })
        }
        playerView = pv
        root.addView(pv)

        val header = buildTopBar(dp)
        topBar = header
        root.addView(header)

        val badge = TextView(this).apply {
            setTextColor(Color.WHITE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 16f)
            setBackgroundColor(Color.parseColor("#B0161B24"))
            val ph = (16 * dp).toInt()
            val pvPad = (10 * dp).toInt()
            setPadding(ph, pvPad, ph, pvPad)
            visibility = View.GONE
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.CENTER
            )
        }
        gestureBadge = badge
        root.addView(badge)

        val errPanel = buildErrorOverlay(dp)
        errorOverlay = errPanel
        root.addView(errPanel)

        attachTouchGestures(pv, audioManager)
        setContentView(root)
        enterImmersiveMode()
        initPlayer()

        activeFlag.set(true)
        pausedFlag.set(false)
        posMsAtomic.set(resumeMs)
        durMsAtomic.set(0L)
        urlAtomic.set(streamUrl)

        statusHandler.removeCallbacks(statusTickRunnable)
        statusHandler.postDelayed(statusTickRunnable, 1000L)
    }

    private fun buildTopBar(dp: Float): LinearLayout {
        return LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(Color.parseColor("#990B0E14"))
            val padH = (12 * dp).toInt()
            val padV = (10 * dp).toInt()
            setPadding(padH, padV, padH, padV)
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.TOP
            )

            addView(makeBarBtn("←", dp) { finish() })
            addView(
                TextView(this@ExoPlayerActivity).apply {
                    text = if (mediaTitle.isNotBlank()) mediaTitle else "AsrX Player"
                    setTextColor(Color.WHITE)
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f)
                    maxLines = 1
                    ellipsize = TextUtils.TruncateAt.END
                    setPadding((10 * dp).toInt(), 0, (10 * dp).toInt(), 0)
                },
                LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            )
            addView(makeBarBtn("Внешний ↗", dp) { openInExternalPlayer() })
        }
    }

    private fun buildErrorOverlay(dp: Float): LinearLayout {
        return LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            setBackgroundColor(Color.parseColor("#E60B0E14"))
            visibility = View.GONE
            val pad = (24 * dp).toInt()
            setPadding(pad, pad, pad, pad)
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )

            val txt = TextView(this@ExoPlayerActivity).apply {
                text = "Не удалось воспроизвести поток во встроенном плеере."
                setTextColor(Color.parseColor("#F3F4F6"))
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f)
                gravity = Gravity.CENTER
                setPadding(0, 0, 0, (16 * dp).toInt())
            }
            errorText = txt
            addView(txt)

            val actions = LinearLayout(this@ExoPlayerActivity).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER
            }
            actions.addView(makeBarBtn("Открыть во внешнем", dp) { openInExternalPlayer() })
            actions.addView(makeBarBtn("Закрыть", dp) { finish() })
            addView(actions)
        }
    }

    private fun makeBarBtn(label: String, dp: Float, onClick: () -> Unit): Button {
        return Button(this).apply {
            text = label
            isAllCaps = false
            setTextColor(Color.WHITE)
            setBackgroundColor(Color.parseColor("#CC232B38"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
            val ph = (12 * dp).toInt()
            setPadding(ph, (6 * dp).toInt(), ph, (6 * dp).toInt())
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply {
                marginStart = (4 * dp).toInt()
                marginEnd = (4 * dp).toInt()
            }
            setOnClickListener { onClick() }
        }
    }

    private fun parseAuthAndCleanUri(rawUrl: String): Pair<Uri, Map<String, String>> {
        val uri = Uri.parse(rawUrl)
        val rawUserInfo = uri.encodedUserInfo
        if (rawUserInfo.isNullOrEmpty()) return uri to emptyMap()
        val colon = rawUserInfo.indexOf(':')
        val user = Uri.decode(if (colon >= 0) rawUserInfo.substring(0, colon) else rawUserInfo)
        val pass = Uri.decode(if (colon >= 0) rawUserInfo.substring(colon + 1) else "")
        val b64 = Base64.encodeToString("$user:$pass".toByteArray(Charsets.UTF_8), Base64.NO_WRAP)
        val cleanAuthority = uri.encodedAuthority?.let { auth ->
            val at = auth.lastIndexOf('@')
            if (at >= 0) auth.substring(at + 1) else auth
        }
        val cleanUri = if (cleanAuthority != null) {
            uri.buildUpon().encodedAuthority(cleanAuthority).build()
        } else {
            uri
        }
        return cleanUri to mapOf("Authorization" to "Basic $b64")
    }

    @OptIn(UnstableApi::class)
    private fun initPlayer() {
        val (cleanUri, authHeaders) = parseAuthAndCleanUri(streamUrl)
        val builder = ExoPlayer.Builder(this)
        if (authHeaders.isNotEmpty()) {
            val httpFactory = DefaultHttpDataSource.Factory()
                .setAllowCrossProtocolRedirects(true)
                .setDefaultRequestProperties(authHeaders)
            builder.setMediaSourceFactory(DefaultMediaSourceFactory(httpFactory))
        }
        val exo = builder.build().apply {
            val attrs = AudioAttributes.Builder()
                .setUsage(C.USAGE_MEDIA)
                .setContentType(C.AUDIO_CONTENT_TYPE_MOVIE)
                .build()
            setAudioAttributes(attrs, true)
            setHandleAudioBecomingNoisy(true)

            val meta = MediaMetadata.Builder().setTitle(mediaTitle).build()
            val item = MediaItem.Builder().setUri(cleanUri).setMediaMetadata(meta).build()
            setMediaItem(item)
            if (resumeMs > 5000L) seekTo(resumeMs)
            playWhenReady = true
            addListener(object : Player.Listener {
                override fun onPlayerError(error: PlaybackException) {
                    Log.w(TAG, "ExoPlayer error: ${error.errorCodeName}: ${error.message}")
                    errorText?.text = "Встроенный плеер не смог открыть поток (${error.errorCodeName}).\nНажмите «Открыть во внешнем»."
                    errorOverlay?.visibility = View.VISIBLE
                }

                override fun onPlaybackStateChanged(playbackState: Int) {
                    if (playbackState == Player.STATE_READY) {
                        errorOverlay?.visibility = View.GONE
                    }
                    updatePlaybackSnapshot(active = true)
                }

                override fun onIsPlayingChanged(isPlaying: Boolean) {
                    pausedFlag.set(!isPlaying)
                    updatePlaybackSnapshot(active = true)
                }
            })
            prepare()
        }
        player = exo
        playerView?.player = exo
    }

    private fun updatePlaybackSnapshot(active: Boolean) {
        if (streamUrl.isBlank()) return
        val exo = player
        val posMs = (exo?.currentPosition ?: 0L).coerceAtLeast(0L)
        val rawDur = exo?.duration ?: 0L
        val durMs = if (rawDur == C.TIME_UNSET || rawDur < 0L) 0L else rawDur
        activeFlag.set(active)
        posMsAtomic.set(posMs)
        durMsAtomic.set(durMs)
        pausedFlag.set(exo?.let { !it.playWhenReady || !it.isPlaying } ?: false)
        urlAtomic.set(streamUrl)
    }

    @SuppressLint("ClickableViewAccessibility")
    private fun attachTouchGestures(pv: PlayerView, audioManager: AudioManager?) {
        var downX = 0f
        var downY = 0f
        val detector = GestureDetector(this, object : GestureDetector.SimpleOnGestureListener() {
            override fun onDoubleTap(e: MotionEvent): Boolean {
                val exo = player ?: return false
                val width = pv.width.coerceAtLeast(1)
                val deltaMs = if (e.x < width / 2f) -10_000L else 10_000L
                val target = (exo.currentPosition + deltaMs).coerceAtLeast(0L)
                exo.seekTo(target)
                showBadge(if (deltaMs < 0) "⏪ −10 сек" else "⏩ +10 сек")
                return true
            }
        })

        pv.setOnTouchListener { view, event ->
            detector.onTouchEvent(event)
            val width = view.width.coerceAtLeast(1)
            val height = view.height.coerceAtLeast(1)
            val slop = 28f * resources.displayMetrics.density

            when (event.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    downX = event.x
                    downY = event.y
                    isDraggingAdjust = false
                    adjustRightSide = event.x > width / 2f
                    startBrightness = window.attributes.screenBrightness.let { if (it in 0f..1f) it else 0.5f }
                    startVolume = audioManager?.getStreamVolume(AudioManager.STREAM_MUSIC) ?: 0
                }
                MotionEvent.ACTION_MOVE -> {
                    val dy = downY - event.y
                    val dx = event.x - downX
                    if (!isDraggingAdjust && abs(dy) > slop && abs(dy) > abs(dx) * 1.3f) {
                        isDraggingAdjust = true
                    }
                    if (isDraggingAdjust) {
                        val deltaRatio = dy / (height * 0.65f)
                        if (adjustRightSide && audioManager != null) {
                            val nextVol = (startVolume + deltaRatio * maxVolume)
                                .roundToInt()
                                .coerceIn(0, maxVolume)
                            audioManager.setStreamVolume(AudioManager.STREAM_MUSIC, nextVol, 0)
                            val pct = ((nextVol.toFloat() / maxVolume) * 100f).roundToInt()
                            showBadge("🔊 $pct%")
                        } else {
                            val nextBr = (startBrightness + deltaRatio).coerceIn(0.05f, 1.0f)
                            val lp = window.attributes
                            lp.screenBrightness = nextBr
                            window.attributes = lp
                            showBadge("☀ ${(nextBr * 100f).roundToInt()}%")
                        }
                        return@setOnTouchListener true
                    }
                }
                MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                    if (isDraggingAdjust) {
                        isDraggingAdjust = false
                        return@setOnTouchListener true
                    }
                }
            }
            false
        }
    }

    private fun showBadge(text: String) {
        val badge = gestureBadge ?: return
        badge.removeCallbacks(hideBadgeRunnable)
        badge.text = text
        badge.visibility = View.VISIBLE
        badge.postDelayed(hideBadgeRunnable, 850L)
    }

    private fun openInExternalPlayer() {
        try {
            val intent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(Uri.parse(streamUrl), "video/*")
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                if (mediaTitle.isNotBlank()) {
                    putExtra("title", mediaTitle)
                    putExtra(Intent.EXTRA_TITLE, mediaTitle)
                    putExtra("name", mediaTitle)
                }
            }
            val chooser = Intent.createChooser(intent, if (mediaTitle.isNotBlank()) mediaTitle else "Открыть в видеоплеере").apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            startActivity(chooser)
            player?.pause()
        } catch (t: Throwable) {
            Log.w(TAG, "External player chooser failed", t)
        }
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent?): Boolean {
        val exo = player
        if (exo != null) {
            when (keyCode) {
                KeyEvent.KEYCODE_DPAD_CENTER, KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE -> {
                    if (exo.isPlaying) exo.pause() else exo.play()
                    playerView?.showController()
                    return true
                }
                KeyEvent.KEYCODE_DPAD_RIGHT, KeyEvent.KEYCODE_MEDIA_FAST_FORWARD -> {
                    exo.seekTo(exo.currentPosition + 10_000L)
                    playerView?.showController()
                    return true
                }
                KeyEvent.KEYCODE_DPAD_LEFT, KeyEvent.KEYCODE_MEDIA_REWIND -> {
                    exo.seekTo((exo.currentPosition - 10_000L).coerceAtLeast(0L))
                    playerView?.showController()
                    return true
                }
            }
        }
        return super.onKeyDown(keyCode, event)
    }

    private fun enterImmersiveMode() {
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                window.insetsController?.let {
                    it.hide(WindowInsets.Type.statusBars() or WindowInsets.Type.navigationBars())
                    it.systemBarsBehavior = WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                }
            } else {
                @Suppress("DEPRECATION")
                window.decorView.systemUiVisibility = (
                    View.SYSTEM_UI_FLAG_FULLSCREEN
                        or View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                        or View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                    )
            }
        } catch (_: Throwable) {
        }
    }

    override fun onPause() {
        super.onPause()
        updatePlaybackSnapshot(active = true)
        player?.pause()
    }

    override fun onDestroy() {
        statusHandler.removeCallbacks(statusTickRunnable)
        updatePlaybackSnapshot(active = false)
        gestureBadge?.removeCallbacks(hideBadgeRunnable)
        playerView?.player = null
        player?.release()
        player = null
        if (currentActivity.get() === this) {
            currentActivity.clear()
        }
        super.onDestroy()
    }
}
