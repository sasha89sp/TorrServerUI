package com.torrserverui.app

import android.app.Activity
import android.content.ComponentName
import android.content.pm.PackageManager
import android.util.Log
import android.widget.Toast

/** Switches the active Android launcher `<activity-alias>` without killing the running app. */
object LauncherIconHelper {
    private const val TAG = "AsrX"
    private val ALIASES = listOf("ClassicBlue", "ArgusDark", "NoBgWhite", "NoBgBlue")

    fun switchAlias(activity: Activity, aliasName: String): Boolean {
        val target = if (aliasName in ALIASES) aliasName else "ClassicBlue"
        return try {
            val pm = activity.packageManager
            val pkg = activity.packageName
            for (alias in ALIASES) {
                val component = ComponentName(pkg, "$pkg.$alias")
                val desiredState = if (alias == target) {
                    PackageManager.COMPONENT_ENABLED_STATE_ENABLED
                } else {
                    PackageManager.COMPONENT_ENABLED_STATE_DISABLED
                }
                if (pm.getComponentEnabledSetting(component) != desiredState) {
                    pm.setComponentEnabledSetting(
                        component,
                        desiredState,
                        PackageManager.DONT_KILL_APP
                    )
                }
            }
            activity.runOnUiThread {
                Toast.makeText(
                    activity,
                    "Иконка на рабочем столе обновится через 1–2 сек.",
                    Toast.LENGTH_SHORT
                ).show()
            }
            true
        } catch (t: Throwable) {
            Log.w(TAG, "Launcher icon alias switch failed for $target", t)
            false
        }
    }
}
