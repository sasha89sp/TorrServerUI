package com.torrserverui.app

import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.graphics.Color
import android.graphics.Typeface
import android.os.Build
import android.os.Bundle
import android.util.TypedValue
import android.view.Gravity
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import java.io.File

/**
 * Plain Activity (never extends NativeActivity) that displays fatal Android startup errors,
 * missing `.so` details, or early Rust panics so launch failures never vanish silently.
 */
class StartupErrorActivity : Activity() {

    companion object {
        const val EXTRA_TITLE = "extra_title"
        const val EXTRA_DETAILS = "extra_details"
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        val titleText = intent?.getStringExtra(EXTRA_TITLE)?.takeIf { it.isNotBlank() }
            ?: "Ошибка запуска TorrServerUI"
        val rawDetails = intent?.getStringExtra(EXTRA_DETAILS)?.takeIf { it.isNotBlank() }
            ?: "Неизвестная ошибка инициализации."

        val diagReport = buildDiagnosticReport(titleText, rawDetails)
        val dp = resources.displayMetrics.density

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Color.parseColor("#11161E"))
            val pad = (16 * dp).toInt()
            setPadding(pad, (24 * dp).toInt(), pad, pad)
        }

        val titleView = TextView(this).apply {
            text = titleText
            setTextColor(Color.parseColor("#FB7185"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 20f)
            typeface = Typeface.DEFAULT_BOLD
        }
        root.addView(titleView)

        val hintView = TextView(this).apply {
            text = "Скопируйте отчёт ниже и отправьте для диагностики (также пишется в adb logcat -s TorrServerUI):"
            setTextColor(Color.parseColor("#9CA3AF"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
            setPadding(0, (6 * dp).toInt(), 0, (12 * dp).toInt())
        }
        root.addView(hintView)

        val bodyView = TextView(this).apply {
            text = diagReport
            setTextColor(Color.parseColor("#E5E7EB"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            typeface = Typeface.MONOSPACE
            setTextIsSelectable(true)
            setBackgroundColor(Color.parseColor("#1B222D"))
            val innerPad = (12 * dp).toInt()
            setPadding(innerPad, innerPad, innerPad, innerPad)
        }

        val scroll = ScrollView(this).apply {
            isFillViewport = true
            addView(bodyView)
        }
        val scrollParams = LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT,
            0,
            1f
        )
        root.addView(scroll, scrollParams)

        val btnBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.END
            setPadding(0, (12 * dp).toInt(), 0, 0)
        }

        val copyBtn = Button(this).apply {
            text = "Копировать отчёт"
            setOnClickListener {
                try {
                    val cm = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                    cm?.setPrimaryClip(ClipData.newPlainText("TorrServerUI Error", diagReport))
                    Toast.makeText(this@StartupErrorActivity, "Отчёт скопирован", Toast.LENGTH_SHORT).show()
                } catch (_: Throwable) {
                }
            }
        }
        val closeBtn = Button(this).apply {
            text = "Закрыть"
            setOnClickListener { finishAffinity() }
        }
        val btnParams = LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.WRAP_CONTENT,
            LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply {
            marginStart = (10 * dp).toInt()
        }
        btnBar.addView(copyBtn)
        btnBar.addView(closeBtn, btnParams)
        root.addView(btnBar)

        setContentView(root)
    }

    private fun buildDiagnosticReport(title: String, details: String): String {
        val libDir = applicationInfo.nativeLibraryDir
        val soFiles = try {
            File(libDir).listFiles()?.map { "${it.name} (${it.length() / 1024} KB)" }?.sorted()
                ?: listOf("<empty or unreadable>")
        } catch (t: Throwable) {
            listOf("<error listing $libDir: ${t.message}>")
        }
        return buildString {
            appendLine("TorrServerUI Startup Diagnostic")
            appendLine("Title: $title")
            appendLine("Android SDK: ${Build.VERSION.SDK_INT} (${Build.VERSION.RELEASE})")
            appendLine("Device: ${Build.MANUFACTURER} ${Build.MODEL}")
            appendLine("Supported ABIs: ${Build.SUPPORTED_ABIS.joinToString(", ")}")
            appendLine("FilesDir: ${filesDir?.absolutePath ?: "<null>"}")
            appendLine("NativeLibDir: $libDir")
            appendLine("NativeLibs: ${soFiles.joinToString(", ")}")
            appendLine()
            appendLine("--- Error Details ---")
            appendLine(details)
        }
    }
}
