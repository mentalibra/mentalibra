package org.mentalibra.app

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import androidx.work.Constraints
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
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
    WorkManager.getInstance(context)
      .enqueueUniquePeriodicWork("sync", ExistingPeriodicWorkPolicy.KEEP, request)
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
    System.loadLibrary("mentalibra_app_lib")
    prepareContext(context.applicationContext)
    return syncOnce(context.dataDir.absolutePath)
  }

  @Synchronized
  private fun prepareContext(context: Context) {
    if (hasContext || hasActivity) return
    installContext(context)
    hasContext = true
  }

  /** Call before Tauri starts: it installs its own context. */
  @Synchronized
  fun makeRoomForActivity() {
    hasActivity = true
    if (hasContext) releaseContext()
    hasContext = false
  }

  private external fun installContext(context: Context)
  private external fun releaseContext()
  private external fun syncOnce(dataFolder: String): Boolean
  private external fun checkNetwork()
}
