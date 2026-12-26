package org.mentalibra.app

import android.util.Log
import org.unifiedpush.android.connector.FailedReason
import org.unifiedpush.android.connector.PushService
import org.unifiedpush.android.connector.data.PushEndpoint
import org.unifiedpush.android.connector.data.PushMessage

/** What the app that wakes this phone has to say. */
class WakeService : PushService() {
  override fun onNewEndpoint(endpoint: PushEndpoint, instance: String) =
    Wake.updateEndpoint(this, endpoint.url)

  /** Whatever it contains: anybody who knows the address may have sent it. */
  override fun onMessage(message: PushMessage, instance: String) = Wake.receiveSignal(this)

  /** The page keeps saying that there is no address yet. */
  override fun onRegistrationFailed(reason: FailedReason, instance: String) {
    Log.w("Mentalibra", "no address to be woken at: $reason")
  }

  override fun onUnregistered(instance: String) = Wake.updateEndpoint(this, null)
}
