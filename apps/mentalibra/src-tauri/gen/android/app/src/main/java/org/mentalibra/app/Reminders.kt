package org.mentalibra.app

import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import java.util.Locale
import java.util.concurrent.TimeUnit

/**
 * Rings and shows notifications for Rust, which decides when and what (see
 * reminder_system.rs and background_reminders.rs). Android never learns what
 * an alarm is for: it would keep that unencrypted.
 */
object Reminders {
  const val ACTION_REMIND = "org.mentalibra.app.REMIND"
  const val ACTION_SPARE = "org.mentalibra.app.REMIND_AGAIN"
  const val ACTION_TEST = "org.mentalibra.app.TEST_REMINDER"
  const val ACTION_OPEN = "org.mentalibra.app.OPEN_REMINDER"

  /** The same numbers as in reminder_system.rs. */
  private const val ALLOWED = 0
  private const val INEXACT = 1
  private const val NOT_ALLOWED = 2

  /** The only channel that makes a sound. Rust names the others. */
  private const val REMINDERS = "reminders"
  /** Vibrates without a sound. */
  private const val ROUTINES = "routines"
  private const val UPDATES = "updates"

  /** Longer than anybody thinks about a question. */
  private const val LONGEST_ANSWER_MINUTES = 5L

  /** Android has used up the alarm by the time it rings. */
  private const val SPARE_ALARM_MINUTES = 15L

  private var hasContext = false

  // Called from Rust.

  @JvmStatic
  fun setAlarm(context: Context, atMillis: Long, isTest: Boolean) {
    setAlarm(context, atMillis, if (isTest) ACTION_TEST else ACTION_REMIND)
    if (!isTest) cancelAlarm(context, ACTION_SPARE)
  }

  @JvmStatic
  fun cancelAlarm(context: Context) {
    cancelAlarm(context, ACTION_REMIND)
    cancelAlarm(context, ACTION_SPARE)
  }

  private fun setAlarm(context: Context, atMillis: Long, action: String) {
    val alarms = context.getSystemService(AlarmManager::class.java)
    val alarm = alarmIntent(context, action)
    if (mayRingExactly(alarms)) {
      try {
        alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, atMillis, alarm)
        return
      } catch (_: SecurityException) {
        // The permission was taken away just now.
      }
    }
    alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, atMillis, alarm)
  }

  private fun cancelAlarm(context: Context, action: String) {
    context.getSystemService(AlarmManager::class.java).cancel(alarmIntent(context, action))
  }

  @JvmStatic
  fun readAccess(context: Context): Int {
    val manager = context.getSystemService(NotificationManager::class.java)
    val channel = manager.getNotificationChannel(REMINDERS)
    return when {
      !NotificationManagerCompat.from(context).areNotificationsEnabled() -> NOT_ALLOWED
      channel?.importance == NotificationManager.IMPORTANCE_NONE -> NOT_ALLOWED
      mayRingExactly(context.getSystemService(AlarmManager::class.java)) -> ALLOWED
      else -> INEXACT
    }
  }

  /** Waits for the answer. Never call it on the main thread. */
  @JvmStatic
  fun requestAccess(context: Context): Int {
    if (readAccess(context) == NOT_ALLOWED) {
      MainActivity.askForNotifications()?.await(LONGEST_ANSWER_MINUTES, TimeUnit.MINUTES)
    }
    return readAccess(context)
  }

  @JvmStatic
  fun readLanguage(): String = Locale.getDefault().toLanguageTag()

  /** Returns whether Android takes it. */
  @JvmStatic
  fun show(
    context: Context,
    channel: String,
    tag: String,
    channelName: String,
    lockScreenText: String,
    title: String,
    lines: String,
  ): Boolean {
    val manager = context.getSystemService(NotificationManager::class.java)
    createChannel(context, channel, channelName)
    val openApp = PendingIntent.getActivity(
      context,
      0,
      Intent(context, MainActivity::class.java).setAction(ACTION_OPEN),
      PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )
    val basis = {
      NotificationCompat.Builder(context, channel)
        .setSmallIcon(R.drawable.ic_reminder)
        .setCategory(NotificationCompat.CATEGORY_REMINDER)
    }
    val onLockScreen = basis().setContentTitle(lockScreenText).build()
    val notification = basis()
      .setContentTitle(title)
      .setContentText(lines.lineSequence().first())
      .setStyle(NotificationCompat.BigTextStyle().bigText(lines))
      .setContentIntent(openApp)
      .setAutoCancel(true)
      // A second one with the same tag replaces the first without a sound.
      .setOnlyAlertOnce(true)
      .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
      .setPublicVersion(onLockScreen)
      .build()
    manager.notify(tag, 0, notification)
    return mayNotify(context) &&
      manager.getNotificationChannel(channel)?.importance != NotificationManager.IMPORTANCE_NONE
  }

  @JvmStatic
  fun hideAll(context: Context) {
    val manager = context.getSystemService(NotificationManager::class.java)
    // An update is no reminder and stays.
    manager.activeNotifications
      .filter { it.notification.channelId != UPDATES }
      .forEach { manager.cancel(it.tag, it.id) }
  }

  // Called from Android.

  /** Returns whether anything was shown. */
  fun ring(context: Context, isTest: Boolean): Boolean {
    if (!isTest) setSpareAlarm(context)
    BackgroundSync.prepare(context)
    return sendReminders(context.dataDir.absolutePath, isTest)
  }

  fun plan(context: Context) {
    setSpareAlarm(context)
    BackgroundSync.prepare(context)
    planReminders(context.dataDir.absolutePath)
  }

  /** Call before Rust sets an alarm or shows anything. */
  @Synchronized
  fun prepare(context: Context) {
    if (hasContext) return
    System.loadLibrary("mentalibra_app_lib")
    hasContext = installContext(context.applicationContext)
  }

  /** Whoever tapped on a reminder wants to see what is on today. */
  fun open(intent: Intent) {
    if (intent.action == ACTION_OPEN) openToday()
  }

  /**
   * If the app ends before it has set the next alarm, this one tries again.
   * It never touches an alarm that is still to ring.
   */
  private fun setSpareAlarm(context: Context) {
    val pause = TimeUnit.MINUTES.toMillis(SPARE_ALARM_MINUTES)
    setAlarm(context, System.currentTimeMillis() + pause, ACTION_SPARE)
  }

  private fun mayNotify(context: Context): Boolean =
    NotificationManagerCompat.from(context).areNotificationsEnabled()

  private fun mayRingExactly(alarms: AlarmManager): Boolean =
    Build.VERSION.SDK_INT < Build.VERSION_CODES.S || alarms.canScheduleExactAlarms()

  /** The action is all that Android keeps about an alarm. */
  private fun alarmIntent(context: Context, action: String): PendingIntent {
    val intent = Intent(context, ReminderReceiver::class.java)
      .setAction(action)
      .addFlags(Intent.FLAG_RECEIVER_FOREGROUND)
    return PendingIntent.getBroadcast(
      context,
      0,
      intent,
      PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )
  }

  /** Once it exists, only its name changes here. The rest is up to the user. */
  private fun createChannel(context: Context, id: String, name: String) {
    val importance = when (id) {
      REMINDERS -> NotificationManager.IMPORTANCE_HIGH
      ROUTINES -> NotificationManager.IMPORTANCE_DEFAULT
      else -> NotificationManager.IMPORTANCE_LOW
    }
    val channel = NotificationChannel(id, name, importance)
    channel.lockscreenVisibility = Notification.VISIBILITY_PRIVATE
    if (id == ROUTINES) {
      channel.setSound(null, null)
      channel.enableVibration(true)
    }
    context.getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
  }

  /** Returns whether it worked. */
  private external fun installContext(context: Context): Boolean
  private external fun openToday()
  private external fun sendReminders(dataFolder: String, isTest: Boolean): Boolean
  private external fun planReminders(dataFolder: String)
}
