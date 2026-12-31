package io.asrx.app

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
import android.webkit.CookieManager
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.TextView
import android.widget.Toast
import androidx.webkit.ProxyConfig
import androidx.webkit.ProxyController
import androidx.webkit.WebViewFeature
import org.json.JSONObject
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.Executors

/**
 * In-app WebView Activity for trailers, tracker auth (RuTracker/Cloudflare), and web browsing
 * with ProxyController support (Tor/AWG), "Send to LibreGet", and RuTracker cookie export.
 */
class WebViewActivity : Activity() {

    companion object {
        const val EXTRA_URL = "extra_url"
        const val EXTRA_TITLE = "extra_title"
        const val EXTRA_PROXY = "extra_proxy"
        const val EXTRA_LIBREGET_PORT = "extra_libreget_port"
        const val EXTRA_COOKIES_DIR = "extra_cookies_dir"

        private val ioExec = Executors.newSingleThreadExecutor()

        fun clearSharedCache(ctx: ContextCompatStub? = null) {
            // Executed via WebViewActivity helper or MainActivity UI thread
        }

        fun clearWebViewDataOnUi(activity: Activity) {
            activity.runOnUiThread {
                try {
                    WebStorage.getInstance().deleteAllData()
                    CookieManager.getInstance().removeAllCookies(null)
                    CookieManager.getInstance().flush()
                    WebView(activity).apply {
                        clearCache(true)
                        clearHistory()
                        destroy()
                    }
                } catch (_: Throwable) {
                }
            }
        }
    }

    object ContextCompatStub

    private var webView: WebView? = null
    private var titleView: TextView? = null
    private var progressBar: ProgressBar? = null
    private var fullscreenContainer: FrameLayout? = null
    private var customView: View? = null
    private var customViewCallback: WebChromeClient.CustomViewCallback? = null
    private var libreGetPort: Int = 0
    private var cookiesDir: String = ""

    private fun applyProxyIfProvided(proxyUrl: String, isOnion: Boolean) {
        if (proxyUrl.isBlank()) {
            try {
                if (WebViewFeature.isFeatureSupported(WebViewFeature.PROXY_OVERRIDE)) {
                    ProxyController.getInstance().clearProxyOverride({ it.run() }, {})
                }
            } catch (_: Throwable) {
            }
            if (isOnion) {
                Toast.makeText(
                    this,
                    "Для .onion включите встроенный Tor в Настройках AsrX",
                    Toast.LENGTH_LONG
                ).show()
            }
            return
        }
        try {
            val normalized = when {
                proxyUrl.startsWith("socks5://", true) ||
                    proxyUrl.startsWith("socks://", true) ||
                    proxyUrl.startsWith("http://", true) ||
                    proxyUrl.startsWith("https://", true) -> proxyUrl
                else -> "http://$proxyUrl"
            }
            if (WebViewFeature.isFeatureSupported(WebViewFeature.PROXY_OVERRIDE)) {
                val cfg = ProxyConfig.Builder()
                    .addProxyRule(normalized)
                    .addDirect()
                    .build()
                ProxyController.getInstance().setProxyOverride(cfg, { it.run() }, {})
            }
        } catch (_: Throwable) {
        }
    }

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        val initialUrl = intent?.getStringExtra(EXTRA_URL)?.trim().orEmpty()
        val initialTitle = intent?.getStringExtra(EXTRA_TITLE)?.trim().orEmpty()
        val proxyUrl = intent?.getStringExtra(EXTRA_PROXY)?.trim().orEmpty()
        libreGetPort = intent?.getIntExtra(EXTRA_LIBREGET_PORT, 0) ?: 0
        cookiesDir = intent?.getStringExtra(EXTRA_COOKIES_DIR)?.trim().orEmpty()

        val uriParsed = Uri.parse(initialUrl)
        val scheme = uriParsed.scheme?.lowercase().orEmpty()
        if (initialUrl.isBlank() || (scheme != "http" && scheme != "https")) {
            finish()
            return
        }
        applyProxyIfProvided(proxyUrl, initialUrl.lowercase().contains(".onion"))

        val dp = resources.displayMetrics.density
        val rootFrame = FrameLayout(this).apply { setBackgroundColor(Color.parseColor("#0F131A")) }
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
            val padH = (8 * dp).toInt()
            val padV = (6 * dp).toInt()
            setPadding(padH, padV, padH, padV)
        }

        val backBtn = makeToolbarButton("←", dp) {
            val wv = webView
            if (wv != null && wv.canGoBack()) wv.goBack() else finish()
        }
        val titleTxt = TextView(this).apply {
            text = if (initialTitle.isNotBlank()) initialTitle else initialUrl
            setTextColor(Color.parseColor("#E5E7EB"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
            setPadding((8 * dp).toInt(), 0, (8 * dp).toInt(), 0)
        }
        titleView = titleTxt

        val lgBtn = makeToolbarButton("⬇ LibreGet", dp) {
            sendCurrentUrlToLibreGet(webView?.url ?: initialUrl)
        }
        val cookieBtn = makeToolbarButton("🔑 Cookies", dp) {
            exportCookiesForCurrentHost(webView?.url ?: initialUrl)
        }
        val extBtn = makeToolbarButton("↗", dp) {
            val current = webView?.url ?: initialUrl
            try {
                startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(current)))
            } catch (_: Throwable) {
            }
        }
        val closeBtn = makeToolbarButton("✕", dp) { finish() }

        topBar.addView(backBtn)
        topBar.addView(titleTxt, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        if (libreGetPort > 0) topBar.addView(lgBtn)
        if (cookiesDir.isNotBlank()) topBar.addView(cookieBtn)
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

        val cm = CookieManager.getInstance()
        cm.setAcceptCookie(true)

        val wv = WebView(this).apply {
            setBackgroundColor(Color.parseColor("#0F131A"))
            cm.setAcceptThirdPartyCookies(this, true)
            settings.javaScriptEnabled = true
            settings.domStorageEnabled = true
            settings.mediaPlaybackRequiresUserGesture = false
            settings.loadWithOverviewMode = true
            settings.useWideViewPort = true
            settings.builtInZoomControls = true
            settings.displayZoomControls = false
            settings.mixedContentMode = WebSettings.MIXED_CONTENT_COMPATIBILITY_MODE

            webViewClient = object : WebViewClient() {
                override fun shouldOverrideUrlLoading(view: WebView?, request: WebResourceRequest?): Boolean {
                    val uri = request?.url ?: return false
                    val s = uri.scheme?.lowercase().orEmpty()
                    if (s == "http" || s == "https") return false
                    return try {
                        startActivity(Intent(Intent.ACTION_VIEW, uri))
                        true
                    } catch (_: Throwable) {
                        true
                    }
                }

                override fun onPageFinished(view: WebView?, url: String?) {
                    val pageTitle = view?.title?.trim().orEmpty()
                    if (pageTitle.isNotBlank()) titleView?.text = pageTitle
                    if (!url.isNullOrBlank() && url.contains("rutracker", ignoreCase = true)) {
                        saveCookiesQuietly(url)
                    }
                }
            }

            setDownloadListener { dlUrl, _, contentDisposition, mimeType, _ ->
                if (dlUrl.isNullOrBlank()) return@setDownloadListener
                val lowerUrl = dlUrl.lowercase()
                val lowerMime = mimeType.orEmpty().lowercase()
                val lowerDisp = contentDisposition.orEmpty().lowercase()
                val isTorrent = lowerUrl.contains(".torrent") ||
                    lowerMime == "application/x-bittorrent" ||
                    lowerDisp.contains(".torrent") ||
                    lowerUrl.startsWith("magnet:")
                if (isTorrent) {
                    try {
                        val intent = Intent(Intent.ACTION_VIEW, Uri.parse(dlUrl)).setPackage(packageName)
                        startActivity(intent)
                        return@setDownloadListener
                    } catch (_: Throwable) {
                    }
                }
                if (libreGetPort > 0 && (lowerUrl.startsWith("http://") || lowerUrl.startsWith("https://"))) {
                    sendCurrentUrlToLibreGet(dlUrl)
                } else {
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
                        addView(view, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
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
        mainCol.addView(wv, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f))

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

    private fun sendCurrentUrlToLibreGet(url: String) {
        if (libreGetPort <= 0 || url.isBlank()) return
        ioExec.execute {
            val ok = try {
                val conn = (URL("http://127.0.0.1:$libreGetPort/api/download").openConnection() as HttpURLConnection).apply {
                    requestMethod = "POST"
                    connectTimeout = 3000
                    readTimeout = 3000
                    doOutput = true
                    setRequestProperty("Content-Type", "application/json")
                }
                val body = JSONObject().put("url", url).toString()
                conn.outputStream.use { it.write(body.toByteArray(Charsets.UTF_8)) }
                val code = conn.responseCode
                conn.disconnect()
                code in 200..299
            } catch (_: Throwable) {
                false
            }
            runOnUiThread {
                Toast.makeText(
                    this,
                    if (ok) "Отправлено в LibreGet" else "Не удалось передать ссылку в LibreGet",
                    Toast.LENGTH_SHORT
                ).show()
            }
        }
    }

    private fun saveCookiesQuietly(currentUrl: String): Int {
        if (cookiesDir.isBlank()) return 0
        return try {
            val cookieStr = CookieManager.getInstance().getCookie(currentUrl).orEmpty()
            if (cookieStr.isBlank()) return 0
            val host = Uri.parse(currentUrl).host?.ifBlank { "rutracker.org" } ?: "rutracker.org"
            val dir = File(cookiesDir).apply { mkdirs() }
            val pairs = cookieStr.split(";").mapNotNull { part ->
                val idx = part.indexOf('=')
                if (idx <= 0) null else part.substring(0, idx).trim() to part.substring(idx + 1).trim()
            }
            if (pairs.isEmpty()) return 0

            val headerFile = File(dir, "rutracker_cookies.txt")
            headerFile.writeText(cookieStr, Charsets.UTF_8)

            val netscape = buildString {
                appendLine("# Netscape HTTP Cookie File")
                val expiry = (System.currentTimeMillis() / 1000L) + 86400L * 90L
                val domain = if (host.startsWith(".")) host else ".$host"
                for ((k, v) in pairs) {
                    appendLine("$domain\tTRUE\t/\tTRUE\t$expiry\t$k\t$v")
                }
            }
            File(dir, "libreget_cookies.txt").writeText(netscape, Charsets.UTF_8)
            CookieManager.getInstance().flush()
            pairs.size
        } catch (_: Throwable) {
            0
        }
    }

    private fun exportCookiesForCurrentHost(currentUrl: String) {
        val count = saveCookiesQuietly(currentUrl)
        Toast.makeText(
            this,
            if (count > 0) "Сохранено $count cookies для трекера/LibreGet" else "Cookies для текущего сайта не найдены",
            Toast.LENGTH_SHORT
        ).show()
    }

    private fun makeToolbarButton(label: String, dp: Float, onClick: () -> Unit): Button {
        return Button(this).apply {
            text = label
            isAllCaps = false
            setTextColor(Color.parseColor("#E5E7EB"))
            setBackgroundColor(Color.parseColor("#232B38"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f)
            minWidth = (36 * dp).toInt()
            minimumWidth = (36 * dp).toInt()
            minHeight = (34 * dp).toInt()
            minimumHeight = (34 * dp).toInt()
            val pad = (8 * dp).toInt()
            setPadding(pad, 0, pad, 0)
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply {
                marginStart = (3 * dp).toInt()
                marginEnd = (3 * dp).toInt()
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
