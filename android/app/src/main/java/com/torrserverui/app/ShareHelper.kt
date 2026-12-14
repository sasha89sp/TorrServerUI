package com.torrserverui.app

import android.app.Activity
import android.content.Intent
import android.util.Log

/** Launches Android's native system share sheet (Telegram, WhatsApp, etc.). */
object ShareHelper {
    private const val TAG = "AsrX"

    fun shareText(activity: Activity, title: String, text: String): Boolean {
        val cleanText = text.trim()
        if (cleanText.isEmpty()) return false
        return try {
            val sendIntent = Intent(Intent.ACTION_SEND).apply {
                type = "text/plain"
                putExtra(Intent.EXTRA_SUBJECT, title.ifBlank { "AsrX" })
                putExtra(Intent.EXTRA_TEXT, cleanText)
            }
            val chooser = Intent.createChooser(sendIntent, title.ifBlank { "Поделиться" }).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            activity.runOnUiThread {
                try {
                    activity.startActivity(chooser)
                } catch (t: Throwable) {
                    Log.w(TAG, "shareText chooser launch failed", t)
                }
            }
            true
        } catch (t: Throwable) {
            Log.w(TAG, "shareText failed", t)
            false
        }
    }
}
