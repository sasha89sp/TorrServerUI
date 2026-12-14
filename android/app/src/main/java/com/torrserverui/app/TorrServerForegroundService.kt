package com.torrserverui.app

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.util.Log
import androidx.core.app.NotificationCompat

class TorrServerForegroundService : Service() {

    companion object {
        private const val TAG = "AsrX"
        const val CHANNEL_ID = "torrserverui_bg_channel"
        const val NOTIFICATION_ID = 8090
        const val EXTRA_REASON = "reason"
    }

    private var wakeLock: PowerManager.WakeLock? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val reason = intent?.getStringExtra(EXTRA_REASON)?.takeIf { it.isNotBlank() }
            ?: "TorrServer работает в фоне"
        try {
            ensureNotificationChannel()
            val notification = buildNotification(reason)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                startForeground(NOTIFICATION_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
            } else {
                startForeground(NOTIFICATION_ID, notification)
            }
            acquireWakeLock()
            return START_STICKY
        } catch (t: Throwable) {
            Log.e(TAG, "Foreground service start failed", t)
            stopSelf()
            return START_NOT_STICKY
        }
    }

    override fun onDestroy() {
        releaseWakeLock()
        super.onDestroy()
    }

    private fun ensureNotificationChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val nm = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
            if (nm.getNotificationChannel(CHANNEL_ID) == null) {
                val ch = NotificationChannel(
                    CHANNEL_ID,
                    "AsrX Background Engine",
                    NotificationManager.IMPORTANCE_LOW
                ).apply {
                    description = "Поддерживает работу TorrServer и офлайн-загрузок в фоне"
                }
                nm.createNotificationChannel(ch)
            }
        }
    }

    private fun buildNotification(reason: String): Notification {
        val openIntent = Intent(this, MainActivity::class.java).apply {
            addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        }
        val piFlags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        val pending = PendingIntent.getActivity(this, 0, openIntent, piFlags)

        val token = AndroidMusicPlayer.activeSessionToken
        val summary = AndroidMusicPlayer.activeTrackSummary
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && token != null && reason.contains("волна", ignoreCase = true)) {
            val text = if (summary.isNotBlank()) summary else reason
            return Notification.Builder(this, CHANNEL_ID)
                .setContentTitle("AsrX • Моя волна")
                .setContentText(text)
                .setSmallIcon(R.drawable.ic_stat_torrserver)
                .setOngoing(true)
                .setContentIntent(pending)
                .setStyle(Notification.MediaStyle().setMediaSession(token))
                .build()
        }

        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setContentTitle("AsrX")
            .setContentText(reason)
            .setSmallIcon(R.drawable.ic_stat_torrserver)
            .setOngoing(true)
            .setContentIntent(pending)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .build()
    }

    private fun acquireWakeLock() {
        if (wakeLock?.isHeld == true) return
        try {
            val pm = getSystemService(Context.POWER_SERVICE) as PowerManager
            wakeLock = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "AsrX::BgWakeLock").apply {
                setReferenceCounted(false)
                acquire(6 * 60 * 60 * 1000L)
            }
        } catch (_: Throwable) {
        }
    }

    private fun releaseWakeLock() {
        try {
            if (wakeLock?.isHeld == true) {
                wakeLock?.release()
            }
        } catch (_: Throwable) {
        } finally {
            wakeLock = null
        }
    }
}
