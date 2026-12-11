package org.mentalibra.push

import android.Manifest
import android.app.Activity
import android.content.pm.PackageManager
import android.os.Build
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import org.unifiedpush.android.connector.UnifiedPush

@TauriPlugin
class PushPlugin(private val activity: Activity) : Plugin(activity) {

    @Command
    fun register(invoke: Invoke) {
        askForNotifications()
        UnifiedPush.tryUseCurrentOrDefaultDistributor(activity) { found ->
            if (found) {
                UnifiedPush.register(activity)
                invoke.resolve(status())
            } else {
                invoke.reject("No UnifiedPush distributor found. Install one, for example ntfy from F-Droid.")
            }
        }
    }

    @Command
    fun status(invoke: Invoke) {
        invoke.resolve(status())
    }

    @Command
    fun unregister(invoke: Invoke) {
        UnifiedPush.unregister(activity)
        PushState.setEndpoint(activity, null)
        invoke.resolve(status())
    }

    private fun status(): JSObject {
        val wakes = JSArray()
        for ((time, size) in PushState.wakes(activity)) {
            wakes.put(JSObject().put("time", time).put("size", size))
        }
        return JSObject()
            .put("distributor", UnifiedPush.getAckDistributor(activity))
            .put("distributors", JSArray(UnifiedPush.getDistributors(activity)))
            .put("endpoint", PushState.endpoint(activity))
            .put("error", PushState.error(activity))
            .put("wakes", wakes)
    }

    private fun askForNotifications() {
        if (Build.VERSION.SDK_INT >= 33 &&
            activity.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            activity.requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 4201)
        }
    }
}
