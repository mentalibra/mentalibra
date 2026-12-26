package org.mentalibra.app

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.util.Log
import kotlin.concurrent.thread

/**
 * Called when an alarm rings, and whenever the alarm is gone or wrong: after a
 * restart of the phone, an update of the app or another time.
 */
class ReminderReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    // The phone stays awake until this is finished.
    val receiving = goAsync()
    val app = context.applicationContext
    thread(name = "reminders") {
      try {
        when (intent.action) {
          Reminders.ACTION_REMIND, Reminders.ACTION_SPARE ->
            log(Reminders.ring(app, isTest = false))
          Reminders.ACTION_TEST -> log(Reminders.ring(app, isTest = true))
          else -> {
            // After an update there may be other jobs than before.
            BackgroundSync.schedule(app)
            if (intent.action == Intent.ACTION_MY_PACKAGE_REPLACED) BackgroundSync.announceUpdate(app)
            Reminders.plan(app)
          }
        }
      } finally {
        receiving.finish()
      }
    }
  }

  private fun log(isShown: Boolean) {
    // Marker for the Android smoke test in CI (scripts/android-smoke-test.sh).
    Log.i("Mentalibra", "mentalibra:alarm-rang shown=$isShown")
  }
}
