package io.asrx.app

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.net.VpnService
import android.os.Build
import android.os.ParcelFileDescriptor
import android.util.Log
import androidx.core.app.NotificationCompat
import java.io.File
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference

/**
 * Android VpnService routing system traffic via hev-socks5-tunnel (libhev-socks5-tunnel.so)
 * into amnezia-box's local SOCKS5 proxy while excluding the AsrX app itself to prevent loops.
 */
class AsrxVpnService : VpnService() {

    companion object {
        private const val TAG = "AsrX-VPN"
        const val CHANNEL_ID = "asrx_vpn_channel"
        const val NOTIFICATION_ID = 8091
        const val ACTION_START = "io.asrx.app.VPN_START"
        const val ACTION_STOP = "io.asrx.app.VPN_STOP"
        const val EXTRA_SOCKS_PORT = "socks_port"
        const val EXTRA_DNS = "dns"

        val isActive = AtomicBoolean(false)
        val lastError = AtomicReference("")

        fun startService(ctx: Context, socksPort: Int, dns: String) {
            val intent = Intent(ctx, AsrxVpnService::class.java).apply {
                action = ACTION_START
                putExtra(EXTRA_SOCKS_PORT, socksPort)
                putExtra(EXTRA_DNS, dns)
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                ctx.startForegroundService(intent)
            } else {
                ctx.startService(intent)
            }
        }

        fun stopService(ctx: Context) {
            try {
                ctx.stopService(Intent(ctx, AsrxVpnService::class.java))
            } catch (t: Throwable) {
                Log.w(TAG, "stopService failed: ${t.message}")
            }
        }
    }

    private var tunInterface: ParcelFileDescriptor? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) {
            teardownTunnel()
            stopForegroundCompat()
            stopSelf()
            return START_NOT_STICKY
        }

        val socksPort = (intent?.getIntExtra(EXTRA_SOCKS_PORT, 2080) ?: 2080).coerceIn(1024, 65535)
        val dns = intent?.getStringExtra(EXTRA_DNS)?.takeIf { it.isNotBlank() } ?: "1.1.1.1"

        try {
            ensureChannel()
            startForeground(NOTIFICATION_ID, buildNotification("TUN активно → SOCKS5 127.0.0.1:$socksPort"))
            setupTunnel(socksPort, dns)
            return START_STICKY
        } catch (t: Throwable) {
            val msg = t.message ?: t.javaClass.simpleName
            Log.e(TAG, "Failed to start VpnService TUN", t)
            lastError.set(msg)
            teardownTunnel()
            stopForegroundCompat()
            stopSelf()
            return START_NOT_STICKY
        }
    }

    private fun setupTunnel(socksPort: Int, dns: String) {
        teardownTunnel()
        val builder = Builder()
            .setSession("AsrX VPN")
            .setMtu(8500)
            .addAddress("10.77.77.2", 30)
            .addRoute("0.0.0.0", 0)
            .addDnsServer(dns)

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            builder.setMetered(false)
        }
        try {
            builder.addDisallowedApplication(packageName)
        } catch (t: Throwable) {
            Log.w(TAG, "addDisallowedApplication failed: ${t.message}")
        }

        val tunFd = builder.establish()
            ?: throw IllegalStateException("VpnService.Builder.establish() returned null (permission revoked or another VPN active)")
        tunInterface = tunFd

        val cfgFile = File(cacheDir, "hev-tun.yml")
        cfgFile.writeText(
            """
            tunnel:
              mtu: 8500
              ipv4: 10.77.77.2
            socks5:
              port: $socksPort
              address: 127.0.0.1
              udp: 'udp'
            misc:
              task-stack-size: 81920
              connect-timeout: 5000
              read-write-timeout: 60000
              log-file: stderr
              log-level: warn
              limit-nofile: 65535
            """.trimIndent(),
            Charsets.UTF_8
        )

        invokeHevStart(cfgFile.absolutePath, tunFd.fd)
        lastError.set("")
        isActive.set(true)
        Log.i(TAG, "Android TUN established (fd=${tunFd.fd}, socks5=127.0.0.1:$socksPort, dns=$dns)")
    }

    private fun invokeHevStart(configPath: String, fd: Int) {
        val cls = Class.forName("hev.htproxy.TProxyService")
        val method = cls.getDeclaredMethod("TProxyStartService", String::class.java, Int::class.javaPrimitiveType)
        method.isAccessible = true
        method.invoke(null, configPath, fd)
    }

    private fun invokeHevStop() {
        try {
            val cls = Class.forName("hev.htproxy.TProxyService")
            val method = cls.getDeclaredMethod("TProxyStopService")
            method.isAccessible = true
            method.invoke(null)
        } catch (t: Throwable) {
            Log.w(TAG, "TProxyStopService error: ${t.message}")
        }
    }

    private fun teardownTunnel() {
        if (isActive.getAndSet(false)) {
            invokeHevStop()
        }
        try {
            tunInterface?.close()
        } catch (_: Throwable) {
        } finally {
            tunInterface = null
        }
    }

    override fun onRevoke() {
        lastError.set("Разрешение VPN отозвано системой")
        teardownTunnel()
        stopForegroundCompat()
        stopSelf()
        super.onRevoke()
    }

    override fun onDestroy() {
        teardownTunnel()
        super.onDestroy()
    }

    private fun stopForegroundCompat() {
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                stopForeground(STOP_FOREGROUND_REMOVE)
            } else {
                @Suppress("DEPRECATION")
                stopForeground(true)
            }
        } catch (_: Throwable) {
        }
    }

    private fun ensureChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val nm = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
            if (nm.getNotificationChannel(CHANNEL_ID) == null) {
                val ch = NotificationChannel(
                    CHANNEL_ID,
                    "AsrX VPN Tunnel",
                    NotificationManager.IMPORTANCE_LOW
                ).apply {
                    description = "Системный TUN-режим через amnezia-box"
                }
                nm.createNotificationChannel(ch)
            }
        }
    }

    private fun buildNotification(text: String): Notification {
        val openIntent = Intent(this, MainActivity::class.java).apply {
            addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        }
        val pi = PendingIntent.getActivity(
            this,
            1,
            openIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setContentTitle("AsrX VPN")
            .setContentText(text)
            .setSmallIcon(R.drawable.ic_stat_asrx)
            .setOngoing(true)
            .setContentIntent(pi)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .build()
    }
}
