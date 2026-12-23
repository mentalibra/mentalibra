package org.mentalibra.app

import android.content.Context
import android.util.Log
import androidx.work.Worker
import androidx.work.WorkerParameters

/** Started by Android every now and then, also while the app is closed. */
class SyncWorker(context: Context, parameters: WorkerParameters) : Worker(context, parameters) {
  override fun doWork(): Result {
    val hasHousehold = BackgroundSync.run(applicationContext)
    // Marker for the Android smoke test in CI (scripts/android-smoke-test.sh).
    Log.i("Mentalibra", "mentalibra:background-sync-finished household=$hasHousehold")
    return Result.success()
  }
}
