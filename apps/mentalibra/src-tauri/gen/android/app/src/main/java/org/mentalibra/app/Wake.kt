package org.mentalibra.app

import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.util.Log
import kotlin.concurrent.thread
import org.unifiedpush.android.connector.UnifiedPush

/**
 * Lets other devices of the household wake this phone, through an app like
 * ntfy (ADR 0012). Rust decides what follows, see wake_system.rs and
 * background_wake.rs.
 */
object Wake {
  private const val SETTINGS = "wake"
  private const val CHOSEN = "distributor"
  private const val NTFY = "io.heckel.ntfy"

  private var hasContext = false

  // Called from Rust.

  /** The chosen app or an empty text, then identifier and name of each app. */
  @JvmStatic
  fun readState(context: Context): Array<String> {
    val apps = UnifiedPush.getDistributors(context)
      .flatMap { listOf(it, readName(context.packageManager, it)) }
    return (listOf(readChosen(context)) + apps).toTypedArray()
  }

  /** The address comes later, see `WakeService`. */
  @JvmStatic
  fun register(context: Context, distributor: String) {
    // Our own note: the library forgets an app that has been removed.
    saveChosen(context, distributor)
    UnifiedPush.saveDistributor(context, distributor)
    UnifiedPush.register(context)
  }

  @JvmStatic
  fun unregister(context: Context) {
    saveChosen(context, "")
    UnifiedPush.removeDistributor(context)
  }

  /** Shows where to get ntfy. */
  @JvmStatic
  fun openStore(isGooglePlay: Boolean) {
    val page = when (isGooglePlay) {
      true -> "https://play.google.com/store/apps/details?id=$NTFY"
      false -> "https://f-droid.org/packages/$NTFY/"
    }
    val intent = Intent(Intent.ACTION_VIEW, Uri.parse(page))
    Handler(Looper.getMainLooper()).post { MainActivity.open(intent) }
  }

  // Called from Android.

  /** The others need the new address, or have to know that there is none. */
  fun updateEndpoint(context: Context, url: String?) {
    val app = context.applicationContext
    // If the phone ends the app before this is done, the next start asks for
    // the address once more.
    thread(name = "wake-endpoint") {
      BackgroundSync.prepare(app)
      updateEndpoint(app.dataDir.absolutePath, url ?: "")
    }
  }

  fun receiveSignal(context: Context) {
    prepare(context)
    val pauseMillis = receiveSignal()
    // Marker for the log of a test device.
    Log.i("Mentalibra", "mentalibra:woken pause=$pauseMillis")
    if (pauseMillis >= 0) BackgroundSync.syncSoon(context, pauseMillis)
  }

  /** Call before Rust registers anything. */
  @Synchronized
  fun prepare(context: Context) {
    if (hasContext) return
    System.loadLibrary("mentalibra_app_lib")
    hasContext = installContext(context.applicationContext)
  }

  private fun readName(packages: PackageManager, app: String): String =
    try {
      packages.getApplicationLabel(packages.getApplicationInfo(app, 0)).toString()
    } catch (_: PackageManager.NameNotFoundException) {
      app
    }

  private fun readChosen(context: Context): String =
    context.getSharedPreferences(SETTINGS, Context.MODE_PRIVATE).getString(CHOSEN, "") ?: ""

  private fun saveChosen(context: Context, distributor: String) {
    context.getSharedPreferences(SETTINGS, Context.MODE_PRIVATE)
      .edit()
      .putString(CHOSEN, distributor)
      .apply()
  }

  /** Returns whether it worked. */
  private external fun installContext(context: Context): Boolean

  /** An empty address means that there is none any more. */
  private external fun updateEndpoint(dataFolder: String, url: String)

  /** How long to wait before syncing, or -1 if a sync is about to start. */
  private external fun receiveSignal(): Long
}
