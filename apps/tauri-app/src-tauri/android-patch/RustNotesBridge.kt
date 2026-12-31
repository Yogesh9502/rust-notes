package com.rustnotes.app

import android.app.DownloadManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.webkit.JavascriptInterface
import android.widget.Toast

/**
 * Lightweight JS bridge wired into MainActivity's WebView so Android users can:
 *  - Open GitHub Releases directly in the default browser.
 *  - Download APKs into the REAL public Downloads folder via DownloadManager
 *    with a live system progress notification and automatic install prompt.
 */
class RustNotesBridge(private val context: Context) {
    private val mainHandler = Handler(Looper.getMainLooper())
    private var activeReceiver: BroadcastReceiver? = null

    private fun isAllowedGithubUrl(raw: String): Boolean {
        val url = raw.trim()
        return url.startsWith("https://github.com/Yogesh9502/rust-notes/")
    }

    private fun safeApkName(raw: String): String {
        val base = raw.trim().substringAfterLast('/').substringAfterLast('\\')
        val cleaned = base.filter { it.isLetterOrDigit() || it == '.' || it == '-' || it == '_' }
        return if (cleaned.lowercase().endsWith(".apk") && cleaned.isNotEmpty()) {
            cleaned
        } else {
            "Rust-Notes-update.apk"
        }
    }

    @JavascriptInterface
    fun openUrl(url: String) {
        if (!isAllowedGithubUrl(url)) return
        mainHandler.post {
            try {
                val intent = Intent(Intent.ACTION_VIEW, Uri.parse(url.trim())).apply {
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                context.startActivity(intent)
            } catch (e: Exception) {
                Toast.makeText(context, "Could not open browser: ${e.message}", Toast.LENGTH_SHORT).show()
            }
        }
    }

    @JavascriptInterface
    fun downloadAndInstallApk(url: String, fileName: String) {
        if (!isAllowedGithubUrl(url)) {
            mainHandler.post {
                Toast.makeText(context, "Blocked unexpected update URL.", Toast.LENGTH_SHORT).show()
            }
            return
        }
        val safeName = safeApkName(fileName)
        mainHandler.post {
            try {
                val dm = context.getSystemService(Context.DOWNLOAD_SERVICE) as DownloadManager
                val request = DownloadManager.Request(Uri.parse(url.trim())).apply {
                    setTitle("Rust Notes Update")
                    setDescription("Downloading $safeName")
                    setMimeType("application/vnd.android.package-archive")
                    setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED)
                    setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, safeName)
                    setAllowedOverMetered(true)
                    setAllowedOverRoaming(true)
                }
                val downloadId = dm.enqueue(request)

                activeReceiver?.let {
                    try {
                        context.unregisterReceiver(it)
                    } catch (_: Exception) {
                    }
                }

                val receiver = object : BroadcastReceiver() {
                    override fun onReceive(ctx: Context, intent: Intent) {
                        val id = intent.getLongExtra(DownloadManager.EXTRA_DOWNLOAD_ID, -1L)
                        if (id != downloadId) return
                        try {
                            context.unregisterReceiver(this)
                        } catch (_: Exception) {
                        }
                        if (activeReceiver === this) activeReceiver = null

                        val apkUri = dm.getUriForDownloadedFile(downloadId)
                        if (apkUri != null) {
                            try {
                                val installIntent = Intent(Intent.ACTION_VIEW).apply {
                                    setDataAndType(apkUri, "application/vnd.android.package-archive")
                                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION)
                                }
                                context.startActivity(installIntent)
                            } catch (_: Exception) {
                                Toast.makeText(
                                    context,
                                    "Saved $safeName — tap notification or Downloads to install.",
                                    Toast.LENGTH_LONG,
                                ).show()
                            }
                        } else {
                            Toast.makeText(
                                context,
                                "Download finished — check your Downloads app.",
                                Toast.LENGTH_LONG,
                            ).show()
                        }
                    }
                }
                activeReceiver = receiver
                val filter = IntentFilter(DownloadManager.ACTION_DOWNLOAD_COMPLETE)
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    context.registerReceiver(receiver, filter, Context.RECEIVER_EXPORTED)
                } else {
                    @Suppress("DEPRECATION")
                    context.registerReceiver(receiver, filter)
                }
                Toast.makeText(context, "Downloading $safeName to Downloads…", Toast.LENGTH_SHORT).show()
            } catch (e: Exception) {
                Toast.makeText(
                    context,
                    "Direct download failed — opening browser instead.",
                    Toast.LENGTH_SHORT,
                ).show()
                openUrl(url)
            }
        }
    }
}
