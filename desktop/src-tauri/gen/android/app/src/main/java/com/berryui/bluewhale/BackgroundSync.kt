package com.berryui.bluewhale

import android.content.Context
import androidx.work.Constraints
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import java.util.concurrent.TimeUnit

/**
 * Schedules the background sync and enters the Rust sync engine.
 *
 * The worker runs in an application process without an activity, so the Rust
 * side installs the JavaVM it receives from JNI before touching the keystore.
 */
object BackgroundSync {
  private const val UNIQUE_PERIODIC = "bluewhale-background-sync"
  private const val UNIQUE_SOON = "bluewhale-sync-soon"
  private const val INTERVAL_HOURS = 1L

  init {
    System.loadLibrary("bluewhale_desktop_lib")
  }

  /** Enqueues the periodic work; an existing schedule is kept. */
  fun schedule(context: Context) {
    val request = PeriodicWorkRequestBuilder<SyncWorker>(INTERVAL_HOURS, TimeUnit.HOURS)
      .setConstraints(networkConstraints())
      .build()
    WorkManager.getInstance(context.applicationContext).enqueueUniquePeriodicWork(
      UNIQUE_PERIODIC,
      ExistingPeriodicWorkPolicy.KEEP,
      request
    )
  }

  /**
   * Runs one sync soon after the application leaves the foreground, so edits
   * made in the app reach the server without waiting for the periodic run.
   */
  fun syncSoon(context: Context) {
    val request = OneTimeWorkRequestBuilder<SyncWorker>()
      .setConstraints(networkConstraints())
      .build()
    WorkManager.getInstance(context.applicationContext).enqueueUniqueWork(
      UNIQUE_SOON,
      ExistingWorkPolicy.REPLACE,
      request
    )
  }

  private fun networkConstraints(): Constraints =
    Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()

  /** Runs one sync pass and returns the JSON outcome from Rust. */
  fun runOnce(context: Context): String =
    nativeSync(context.applicationContext.dataDir.absolutePath)

  @JvmStatic
  private external fun nativeSync(dataDir: String): String
}
