package org.mentalibra.push

import android.app.NotificationChannel
import android.app.NotificationManager
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import org.unifiedpush.android.connector.FailedReason
import org.unifiedpush.android.connector.PushService
import org.unifiedpush.android.connector.data.PushEndpoint
import org.unifiedpush.android.connector.data.PushMessage
import java.text.DateFormat
import java.util.Date

/**
 * Started by the UnifiedPush distributor. A message is only a wake signal:
 * its content is ignored. The real app will start a sync here (#15); the
 * spike records the time and shows a notification.
 */
class WakeService : PushService() {
    override fun onNewEndpoint(endpoint: PushEndpoint, instance: String) {
        PushState.setEndpoint(this, endpoint.url)
    }

    override fun onMessage(message: PushMessage, instance: String) {
        val now = System.currentTimeMillis()
        PushState.addWake(this, now, message.content.size)
        notifyWake(now)
    }

    override fun onRegistrationFailed(reason: FailedReason, instance: String) {
        PushState.setError(this, "registration failed: $reason")
    }

    override fun onUnregistered(instance: String) {
        PushState.setEndpoint(this, null)
    }

    private fun notifyWake(time: Long) {
        val manager = NotificationManagerCompat.from(this)
        if (!manager.areNotificationsEnabled()) return
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val channel = NotificationChannel(CHANNEL, "Wake test", NotificationManager.IMPORTANCE_DEFAULT)
            getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
        }
        val text = "Wake signal received at " + DateFormat.getTimeInstance().format(Date(time))
        val notification = NotificationCompat.Builder(this, CHANNEL)
            .setSmallIcon(applicationInfo.icon)
            .setContentTitle("Mentalibra")
            .setContentText(text)
            .setAutoCancel(true)
            .build()
        try {
            manager.notify(NOTIFICATION_ID, notification)
        } catch (e: SecurityException) {
            // Permission revoked meanwhile; the time is still recorded.
        }
    }

    companion object {
        private const val CHANNEL = "wake-test"
        private const val NOTIFICATION_ID = 4200
    }
}
