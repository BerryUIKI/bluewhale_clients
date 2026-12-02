package com.berryui.bluewhale

import android.os.Bundle
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    BackgroundSync.schedule(applicationContext)
  }

  override fun onStart() {
    super.onStart()
    // Returning to the task reopens the ledger within the grace period or
    // leaves the application locked.
    LockBridge.requestForeground()
  }

  override fun onStop() {
    // Configuration changes recreate the activity; the document picker is a
    // system flow the application started, so neither counts as leaving.
    if (!isChangingConfigurations && !PlatformPlugin.documentPickerActive) {
      LockBridge.requestBackground()
    }
    super.onStop()
    // Leaving the app is a good moment to push local edits in the background.
    BackgroundSync.syncSoon(applicationContext)
  }
}
