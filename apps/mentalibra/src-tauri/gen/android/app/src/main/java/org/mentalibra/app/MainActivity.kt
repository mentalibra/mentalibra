package org.mentalibra.app

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.print.PrintAttributes
import android.print.PrintManager
import android.provider.Settings
import android.util.Log
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import java.lang.ref.WeakReference
import java.util.concurrent.CountDownLatch

class MainActivity : TauriActivity() {
  private var answer: CountDownLatch? = null
  private var askedAt = 0L

  private val question =
    registerForActivityResult(ActivityResultContracts.RequestPermission()) { isGranted ->
      // Whoever refused twice is not asked by Android any more.
      val wasShown = SystemClock.elapsedRealtime() - askedAt > SHORTEST_QUESTION_MILLIS
      if (!isGranted && !wasShown) openNotificationSettings()
      answer?.countDown()
      answer = null
    }

  private val folderQuestion =
    registerForActivityResult(ActivityResultContracts.OpenDocumentTree(), Backups::answer)

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    BackgroundSync.startActivity(this) { super.onCreate(savedInstanceState) }
    current = WeakReference(this)
    BackgroundSync.schedule(applicationContext)
    BackgroundSync.watchNetwork(applicationContext)
  }

  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    Reminders.open(intent)
  }

  /**
   * Opens the print dialog of Android for what the page shows, which can also
   * save a PDF file. Rust calls it by name on the main thread (see
   * print_dialog.rs). Returns whether the dialog is there.
   */
  fun printPage(page: WebView, title: String): Boolean {
    val printing = getSystemService(PRINT_SERVICE) as? PrintManager ?: return false
    val paper = PrintAttributes.Builder()
      .setMediaSize(PrintAttributes.MediaSize.ISO_A4.asLandscape())
      .build()
    return try {
      printing.print(title, page.createPrintDocumentAdapter(title), paper)
      true
    } catch (error: RuntimeException) {
      Log.w("Mentalibra", "Android does not open the print dialog", error)
      false
    }
  }

  private fun ask(answer: CountDownLatch) {
    val isAsked = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
      checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PERMISSION_GRANTED
    if (isAsked) {
      this.answer?.countDown()
      this.answer = answer
      askedAt = SystemClock.elapsedRealtime()
      question.launch(Manifest.permission.POST_NOTIFICATIONS)
    } else {
      openNotificationSettings()
      answer.countDown()
    }
  }

  private fun askForFolder() {
    try {
      folderQuestion.launch(null)
    } catch (error: ActivityNotFoundException) {
      Log.w("Mentalibra", "This device lets nobody choose a folder", error)
      Backups.answer(null)
    }
  }

  private fun openNotificationSettings() {
    startActivity(
      Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
        .putExtra(Settings.EXTRA_APP_PACKAGE, packageName)
    )
  }

  companion object {
    private const val PERMISSION_GRANTED =
      android.content.pm.PackageManager.PERMISSION_GRANTED

    /** Nobody answers faster than that. */
    private const val SHORTEST_QUESTION_MILLIS = 300L

    private var current = WeakReference<MainActivity>(null)

    /**
     * Opens a page of Android in front of the app, but only if ours is open:
     * nothing may appear out of the blue. Returns whether it worked. Call it
     * on the main thread.
     */
    fun open(intent: Intent): Boolean {
      val activity = current.get() ?: return false
      if (!Updates.isAppOpen()) return false
      return try {
        activity.startActivity(intent)
        true
      } catch (error: RuntimeException) {
        Log.w("Mentalibra", "Android does not open this page", error)
        false
      }
    }

    /** `Backups` hears of the answer. Returns false without an open page. */
    fun askForFolder(): Boolean {
      val activity = current.get() ?: return false
      activity.runOnUiThread { activity.askForFolder() }
      return true
    }

    /** Counts down once there is an answer. Null without an open page. */
    fun askForNotifications(): CountDownLatch? {
      val activity = current.get() ?: return null
      val answer = CountDownLatch(1)
      activity.runOnUiThread { activity.ask(answer) }
      return answer
    }
  }
}
