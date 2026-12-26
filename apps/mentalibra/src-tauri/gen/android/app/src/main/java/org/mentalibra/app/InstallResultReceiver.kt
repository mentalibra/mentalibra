package org.mentalibra.app

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller

/** Only Android reaches it, through the intent that [Updates] hands over. */
class InstallResultReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    val session = intent.getIntExtra(PackageInstaller.EXTRA_SESSION_ID, -1)
    val status =
      intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)
    @Suppress("DEPRECATION") // The replacement needs Android 13.
    val question = intent.getParcelableExtra<Intent>(Intent.EXTRA_INTENT)
    Updates.answer(context.applicationContext, session, status, question)
  }
}
