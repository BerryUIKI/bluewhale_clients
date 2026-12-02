package com.berryui.bluewhale

import android.os.Bundle
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    BackgroundSync.schedule(applicationContext)
  }

  override fun onUserLeaveHint() {
    super.onUserLeaveHint()
    // The user is leaving the task: engage the app lock if it is enabled.
    LockBridge.requestLock()
  }

  override fun onStop() {
    super.onStop()
    // Leaving the app is a good moment to push local edits in the background.
    BackgroundSync.syncSoon(applicationContext)
  }
}
