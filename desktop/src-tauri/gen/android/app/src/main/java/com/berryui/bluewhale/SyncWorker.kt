package com.berryui.bluewhale

import android.content.Context
import androidx.work.Worker
import androidx.work.WorkerParameters
import org.json.JSONObject

/**
 * Periodic WorkManager worker that runs one background sync pass.
 *
 * A failure is recorded on the ledger by the Rust side; the worker only posts
 * the opt-in notification and otherwise reports success so the next period
 * retries instead of backing off.
 */
class SyncWorker(context: Context, params: WorkerParameters) : Worker(context, params) {
  override fun doWork(): Result {
    val outcome = try {
      BackgroundSync.runOnce(applicationContext)
    } catch (error: Throwable) {
      return Result.success()
    }
    try {
      val result = JSONObject(outcome)
      if (result.optString("status") == "failed" && result.optBoolean("notify", false)) {
        Notifications.postSyncFailure(applicationContext)
      }
    } catch (error: Exception) {
      // A malformed result must not crash the worker.
    }
    return Result.success()
  }
}
