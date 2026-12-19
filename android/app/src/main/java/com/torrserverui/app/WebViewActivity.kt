package com.torrserverui.app

import android.annotation.SuppressLint
import android.app.Activity
import android.content.Intent
import android.graphics.Color
import android.net.Uri
import android.os.Bundle
import android.text.TextUtils
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.TextView

/**
 * In-app WebView Activity used when the user chooses "Встроенное окно" for trailer,
 * Kinopoisk/IMDb, or tracker topic links on Android.
 */
class WebViewActivity : Activity() {

    companion object {
        const val EXTRA_URL = "extra_url"
        const val EXTRA_TITLE = "extra_title"
        const val EXTRA_PROXY = "extra_proxy"
    }

    private fun applyProxyIfProvided(proxyUrl: String, isOnion: Boolean) {
        if (proxyUrl.isBlank()) {
            if (isOnion) {
                android.widget.Toast.makeText(
                    this,
                    "Для .onion включите встроенный Tor в Настройках AsrX",
                    android.widget.Toast.LENGTH_LONG
                ).show()
            }
            return
        }
        try {
            val cleaned = proxyUrl.removePrefix("http://").removePrefix("https://").trim()
            val host = cleaned.substringBefore(":")
            val port = cleaned.substringAfter(":", "").substringBefore("/")
            if (host.isNotBlank() && port.isNotBlank()) {
                System.setProperty("http.proxyHost", host)
                System.setProperty("http.proxyPort", port)
                System.setProperty("https.proxyHost", host)
                System.setProperty("https.proxyPort", port)
            }
            // Also apply ProxyController via reflection when androidx.webkit is present on device/APK.
            val pcCls = Class.forName("androidx.webkit.ProxyController")
            val getInst = pcCls.getMethod("getInstance")
            val pc = getInst.invoke(null)
            val cfgBuilderCls = Class.forName("androidx.webkit.ProxyConfig\$Builder")
            val builder = cfgBuilderCls.getDeclaredConstructor().newInstance()
            val addRule = cfgBuilderCls.getMethod("addProxyRule", String::class.java)
            addRule.invoke(builder, if (proxyUrl.startsWith("http")) proxyUrl else "http://$proxyUrl")
            val cfg = cfgBuilderCls.getMethod("build").invoke(builder)
            val cfgCls = Class.forName("androidx.webkit.ProxyConfig")
            val exec = java.util.concurrent.Executor { r -> r.run() }
            val run = Runnable {}
            pcCls.getMethod("setProxyOverride", cfgCls, java.util.concurrent.Executor::class.java, Runnable::class.java)
                .invoke(pc, cfg, exec, run)
        } catch (_: Throwable) {
        }
    }

    private var webView: WebView? = null
    private var titleView: TextView? = null
    private var progressBar: ProgressBar? = null
    private var fullscreenContainer: FrameLayout? = null
    private var customView: View? = null
    private var customViewCallback: WebChromeClient.CustomViewCallback? = null

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        val initialUrl = intent?.getStringExtra(EXTRA_URL)?.trim().orEmpty()
        val initialTitle = intent?.getStringExtra(EXTRA_TITLE)?.trim().orEmpty()
        val proxyUrl = intent?.getStringExtra(EXTRA_PROXY)?.trim().orEmpty()
        if (initialUrl.isBlank()) {
            finish()
            return
        }
        applyProxyIfProvided(proxyUrl, initialUrl.lowercase().contains(".onion"))

        val dp = resources.displayMetrics.density
        val rootFrame = FrameLayout(this).apply {
            setBackgroundColor(Color.parseColor("#0F131A"))
        }

        val mainCol = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
        }

        val topBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(Color.parseColor("#161B24"))
            val padH = (10 * dp).toInt()
            val padV = (8 * dp).toInt()
            setPadding(padH, padV, padH, padV)
        }

        val backBtn = makeToolbarButton("←", dp) {
            val wv = webView
            if (wv != null && wv.canGoBack()) {
                wv.goBack()
            } else {
                finish()
            }
        }
        val titleTxt = TextView(this).apply {
            text = if (initialTitle.isNotBlank()) initialTitle else initialUrl
            setTextColor(Color.parseColor("#E5E7EB"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
            setPadding((10 * dp).toInt(), 0, (10 * dp).toInt(), 0)
        }
        titleView = titleTxt

        val extBtn = makeToolbarButton("↗", dp) {
            val current = webView?.url ?: initialUrl
            try {
                startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(current)))
            } catch (_: Throwable) {
            }
        }
        val closeBtn = makeToolbarButton("✕", dp) {
            finish()
        }

        topBar.addView(backBtn)
        topBar.addView(
            titleTxt,
            LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
        )
        topBar.addView(extBtn)
        topBar.addView(closeBtn)
        mainCol.addView(topBar)

        val pBar = ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply {
            max = 100
            progress = 10
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                (3 * dp).toInt().coerceAtLeast(2)
            )
        }
        progressBar = pBar
        mainCol.addView(pBar)

        val wv = WebView(this).apply {
            setBackgroundColor(Color.parseColor("#0F131A"))
            settings.javaScriptEnabled = true
            settings.domStorageEnabled = true
            settings.mediaPlaybackRequiresUserGesture = false
            settings.loadWithOverviewMode = true
            settings.useWideViewPort = true
            settings.builtInZoomControls = true
            settings.displayZoomControls = false
            settings.mixedContentMode = WebSettings.MIXED_CONTENT_COMPATIBILITY_MODE

            webViewClient = object : WebViewClient() {
                override fun shouldOverrideUrlLoading(
                    view: WebView?,
                    request: WebResourceRequest?
                ): Boolean {
                    val uri = request?.url ?: return false
                    val scheme = uri.scheme?.lowercase().orEmpty()
                    if (scheme == "http" || scheme == "https") {
                        return false
                    }
                    return try {
                        startActivity(Intent(Intent.ACTION_VIEW, uri))
                        true
                    } catch (_: Throwable) {
                        true
                    }
                }

                override fun onPageFinished(view: WebView?, url: String?) {
                    val pageTitle = view?.title?.trim().orEmpty()
                    if (pageTitle.isNotBlank()) {
                        titleView?.text = pageTitle
                    }
                }
            }

            setDownloadListener { dlUrl, _, contentDisposition, mimeType, _ ->
                val lowerUrl = dlUrl.orEmpty().lowercase()
                val lowerMime = mimeType.orEmpty().lowercase()
                val lowerDisp = contentDisposition.orEmpty().lowercase()
                val isTorrent = lowerUrl.contains(".torrent")
                    || lowerMime == "application/x-bittorrent"
                    || lowerDisp.contains(".torrent")
                    || lowerUrl.starts_with("magnet:")
                if (dlUrl.isNullOrBlank()) return@setDownloadListener
                try {
                    val intent = Intent(Intent.ACTION_VIEW, Uri.parse(dlUrl))
                    if (isTorrent) {
                        intent.setPackage(packageName)
                    }
                    startActivity(intent)
                } catch (_: Throwable) {
                    try {
                        startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(dlUrl)))
                    } catch (_: Throwable) {
                    }
                }
            }

            webChromeClient = object : WebChromeClient() {
                override fun onProgressChanged(view: WebView?, newProgress: Int) {
                    progressBar?.let { pb ->
                        pb.progress = newProgress
                        pb.visibility = if (newProgress >= 100) View.GONE else View.VISIBLE
                    }
                }

                override fun onShowCustomView(view: View?, callback: CustomViewCallback?) {
                    if (view == null) return
                    customView?.let {
                        fullscreenContainer?.removeView(it)
                        customViewCallback?.onCustomViewHidden()
                    }
                    customView = view
                    customViewCallback = callback
                    fullscreenContainer?.apply {
                        removeAllViews()
                        addView(
                            view,
                            FrameLayout.LayoutParams(
                                ViewGroup.LayoutParams.MATCH_PARENT,
                                ViewGroup.LayoutParams.MATCH_PARENT
                            )
                        )
                        visibility = View.VISIBLE
                    }
                }

                override fun onHideCustomView() {
                    customView?.let { fullscreenContainer?.removeView(it) }
                    customView = null
                    customViewCallback?.onCustomViewHidden()
                    customViewCallback = null
                    fullscreenContainer?.visibility = View.GONE
                }
            }
        }
        webView = wv
        mainCol.addView(
            wv,
            LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f)
        )

        val fsOverlay = FrameLayout(this).apply {
            setBackgroundColor(Color.BLACK)
            visibility = View.GONE
        }
        fullscreenContainer = fsOverlay

        rootFrame.addView(mainCol)
        rootFrame.addView(fsOverlay)
        setContentView(rootFrame)

        wv.loadUrl(initialUrl)
    }

    private fun makeToolbarButton(label: String, dp: Float, onClick: () -> Unit): Button {
        return Button(this).apply {
            text = label
            setTextColor(Color.parseColor("#E5E7EB"))
            setBackgroundColor(Color.parseColor("#232B38"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f)
            minWidth = (42 * dp).toInt()
            minimumWidth = (42 * dp).toInt()
            minHeight = (36 * dp).toInt()
            minimumHeight = (36 * dp).toInt()
            val pad = (8 * dp).toInt()
            setPadding(pad, 0, pad, 0)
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

    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        if (customView != null) {
            customViewCallback?.onCustomViewHidden()
            return
        }
        val wv = webView
        if (wv != null && wv.canGoBack()) {
            wv.goBack()
            return
        }
        super.onBackPressed()
    }

    override fun onDestroy() {
        webView?.apply {
            stopLoading()
            destroy()
        }
        webView = null
        super.onDestroy()
    }
}
