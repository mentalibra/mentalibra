package org.mentalibra.app

import android.content.Context
import android.util.Log
import androidx.work.Worker
import androidx.work.WorkerParameters

/** Keeps the app up to date, also while it is closed. */
class UpdateWorker(context: Context, parameters: WorkerParameters) : Worker(context, parameters) {
  override fun doWork(): Result {
    Updates.run(applicationContext)
    // Marker for the Android smoke test in CI (scripts/android-smoke-test.sh).
    Log.i("Mentalibra", "mentalibra:update-check-finished")
    return Result.success()
  }
}
