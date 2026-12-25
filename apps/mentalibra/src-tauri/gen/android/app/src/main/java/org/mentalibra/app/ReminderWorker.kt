package org.mentalibra.app

import android.content.Context
import androidx.work.Worker
import androidx.work.WorkerParameters

/**
 * Sets the alarm again now and then. Android removes it without a word, for
 * example when somebody forbids exact alarms.
 */
class ReminderWorker(context: Context, parameters: WorkerParameters) :
  Worker(context, parameters) {
  override fun doWork(): Result {
    Reminders.plan(applicationContext)
    return Result.success()
  }
}
