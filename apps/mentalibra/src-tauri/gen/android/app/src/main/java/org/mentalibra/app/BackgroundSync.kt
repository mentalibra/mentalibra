package org.mentalibra.app

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import androidx.work.Constraints
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequest
import androidx.work.PeriodicWorkRequest
import androidx.work.WorkManager
import java.util.concurrent.TimeUnit

/**
 * Syncs with the other devices of the household while the app is closed
 * (ADR 0012), and tells the app about another network. The work itself is done
 * in Rust, see background_sync.rs.
 */
object BackgroundSync {
  /** The shortest pause that Android allows. */
  private const val PAUSE_MINUTES = 15L

  /** In case Android has lost the alarm. Needs no network. */
  private const val CHECK_HOURS = 1L

  /** Rust decides whether it is really time to look for an update. */
  private const val UPDATE_HOURS = 1L

  private var hasContext = false
  private var hasActivity = false
  private var isWatching = false

  /** Keeps an earlier schedule, so that starting the app does not delay it. */
  fun schedule(context: Context) {
    val online = Constraints.Builder()
      .setRequiredNetworkType(NetworkType.CONNECTED)
      .build()
    val request = PeriodicWorkRequest
      .Builder(SyncWorker::class.java, PAUSE_MINUTES, TimeUnit.MINUTES)
      .setConstraints(online)
      .build()
    val check = PeriodicWorkRequest
      .Builder(ReminderWorker::class.java, CHECK_HOURS, TimeUnit.HOURS)
      .build()
    // A job of its own: it must run even if every sync ends in a crash.
    val update = PeriodicWorkRequest
      .Builder(UpdateWorker::class.java, UPDATE_HOURS, TimeUnit.HOURS)
      .setConstraints(online)
      .build()
    val manager = WorkManager.getInstance(context)
    manager.enqueueUniquePeriodicWork("sync", ExistingPeriodicWorkPolicy.KEEP, request)
    manager.enqueueUniquePeriodicWork("reminders", ExistingPeriodicWorkPolicy.KEEP, check)
    manager.enqueueUniquePeriodicWork("updates", ExistingPeriodicWorkPolicy.KEEP, update)
  }

  /** Android has just replaced the app. Tells about it soon, also offline. */
  fun announceUpdate(context: Context) {
    val request = OneTimeWorkRequest.from(UpdateWorker::class.java)
    WorkManager.getInstance(context).enqueue(request)
  }

  /** Only once the app has started: before that, Rust has nothing to check. */
  @Synchronized
  fun watchNetwork(context: Context) {
    if (isWatching) return
    isWatching = true
    context.getSystemService(ConnectivityManager::class.java)
      .registerDefaultNetworkCallback(object : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(network: Network) = checkNetwork()
      })
  }

  /** Returns whether this device has a household. */
  fun run(context: Context): Boolean {
    prepare(context)
    return syncOnce(context.dataDir.absolutePath)
  }

  /** Call before anything in Rust, unless the app is open anyway. */
  fun prepare(context: Context) {
    Reminders.prepare(context)
    prepareContext(context.applicationContext)
  }

  /**
   * Tauri installs its own context and refuses to replace another one. In
   * between there is none, so everything that takes a moment only waits. A
   * sync takes too long for that.
   */
  @Synchronized
  fun startActivity(context: Context, start: () -> Unit) {
    makeRoomForActivity()
    start()
    Reminders.prepare(context)
    Updates.prepare(context)
    resumeWork()
  }

  @Synchronized
  private fun prepareContext(context: Context) {
    if (hasContext || hasActivity) return
    installContext(context)
    hasContext = true
  }

  private fun makeRoomForActivity() {
    hasActivity = true
    if (hasContext) releaseContext()
    hasContext = false
  }

  private external fun installContext(context: Context)
  private external fun releaseContext()
  private external fun resumeWork()
  private external fun syncOnce(dataFolder: String): Boolean
  private external fun checkNetwork()
}
