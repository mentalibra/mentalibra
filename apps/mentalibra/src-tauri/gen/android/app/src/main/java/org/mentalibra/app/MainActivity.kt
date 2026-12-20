package org.mentalibra.app

import android.os.Bundle
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    BackgroundSync.makeRoomForActivity()
    super.onCreate(savedInstanceState)
    BackgroundSync.schedule(applicationContext)
    BackgroundSync.watchNetwork(applicationContext)
  }
}
