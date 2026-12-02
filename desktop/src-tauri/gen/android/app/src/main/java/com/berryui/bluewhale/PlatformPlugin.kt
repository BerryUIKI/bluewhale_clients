package com.berryui.bluewhale

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.result.ActivityResult
import androidx.biometric.BiometricManager
import androidx.biometric.BiometricPrompt
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.fragment.app.FragmentActivity
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.util.concurrent.Executor

@InvokeArg
class AuthenticateArgs {
  var title: String = ""
  var subtitle: String = ""
}

@InvokeArg
class SaveExportArgs {
  lateinit var fileName: String
  lateinit var content: String
}

/**
 * Platform actions that need the activity: the biometric prompt, the document
 * picker, and the notification permission. The Rust bridge calls these through
 * Tauri's mobile plugin bridge.
 */
@TauriPlugin(
  permissions = [
    Permission(
      alias = "notifications",
      strings = [Manifest.permission.POST_NOTIFICATIONS]
    )
  ]
)
class PlatformPlugin(private val activity: Activity) : Plugin(activity) {
  private var pendingExport: SaveExportArgs? = null

  companion object {
    /**
     * Whether the document picker is open. The picker is a system flow the
     * application started, so the activity stopping for it must not engage the
     * application lock.
     */
    @Volatile
    var documentPickerActive: Boolean = false
  }

  @Command
  fun status(invoke: Invoke) {
    val manager = BiometricManager.from(activity)
    val allowed =
      BiometricManager.Authenticators.BIOMETRIC_WEAK or
        BiometricManager.Authenticators.DEVICE_CREDENTIAL
    val available = manager.canAuthenticate(allowed) == BiometricManager.BIOMETRIC_SUCCESS
    invoke.resolve(JSObject().put("available", available))
  }

  @Command
  fun authenticate(invoke: Invoke) {
    val args = invoke.parseArgs(AuthenticateArgs::class.java)
    val fragmentActivity = activity as? FragmentActivity
    if (fragmentActivity == null) {
      invoke.resolve(JSObject().put("authenticated", false).put("reason", "unavailable"))
      return
    }
    val executor: Executor = ContextCompat.getMainExecutor(activity)
    val callback = object : BiometricPrompt.AuthenticationCallback() {
      override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
        invoke.resolve(JSObject().put("authenticated", true))
      }

      override fun onAuthenticationError(errorCode: Int, errString: CharSequence) {
        val reason = when (errorCode) {
          BiometricPrompt.ERROR_USER_CANCELED,
          BiometricPrompt.ERROR_NEGATIVE_BUTTON,
          BiometricPrompt.ERROR_CANCELED -> "canceled"

          BiometricPrompt.ERROR_LOCKOUT,
          BiometricPrompt.ERROR_LOCKOUT_PERMANENT -> "lockout"

          BiometricPrompt.ERROR_NO_BIOMETRICS -> "unavailable"
          else -> "error"
        }
        invoke.resolve(JSObject().put("authenticated", false).put("reason", reason))
      }
    }
    val prompt = BiometricPrompt(fragmentActivity, executor, callback)
    val info = BiometricPrompt.PromptInfo.Builder()
      .setTitle(args.title)
      .setSubtitle(args.subtitle)
      .setAllowedAuthenticators(
        BiometricManager.Authenticators.BIOMETRIC_WEAK or
          BiometricManager.Authenticators.DEVICE_CREDENTIAL
      )
      .build()
    try {
      prompt.authenticate(info)
    } catch (error: Exception) {
      invoke.resolve(JSObject().put("authenticated", false).put("reason", "unavailable"))
    }
  }

  @Command
  fun saveExport(invoke: Invoke) {
    val args = invoke.parseArgs(SaveExportArgs::class.java)
    pendingExport = args
    val intent = Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
      addCategory(Intent.CATEGORY_OPENABLE)
      type = "application/json"
      putExtra(Intent.EXTRA_TITLE, args.fileName)
    }
    documentPickerActive = true
    try {
      startActivityForResult(invoke, intent, "saveExportResult")
    } catch (error: Exception) {
      pendingExport = null
      documentPickerActive = false
      invoke.reject("Could not open the document picker")
    }
  }

  @ActivityCallback
  fun saveExportResult(invoke: Invoke?, result: ActivityResult) {
    val args = pendingExport
    pendingExport = null
    documentPickerActive = false
    if (invoke == null) {
      return
    }
    if (result.resultCode != Activity.RESULT_OK || args == null) {
      invoke.resolve(JSObject().put("saved", false))
      return
    }
    val uri = result.data?.data
    if (uri == null) {
      invoke.resolve(JSObject().put("saved", false))
      return
    }
    try {
      val stream = activity.contentResolver.openOutputStream(uri)
        ?: throw IllegalStateException("no output stream")
      stream.use { it.write(args.content.toByteArray(Charsets.UTF_8)) }
    } catch (error: Exception) {
      invoke.reject("Could not write the export file")
      return
    }
    invoke.resolve(JSObject().put("saved", true).put("location", uri.toString()))
  }

  @Command
  fun requestNotificationPermission(invoke: Invoke) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU ||
      ContextCompat.checkSelfPermission(
        activity,
        Manifest.permission.POST_NOTIFICATIONS
      ) == PackageManager.PERMISSION_GRANTED
    ) {
      invoke.resolve(JSObject().put("granted", true))
      return
    }
    requestPermissionForAlias("notifications", invoke, "notificationPermission")
  }

  @PermissionCallback
  fun notificationPermission(invoke: Invoke) {
    val granted = ContextCompat.checkSelfPermission(
      activity,
      Manifest.permission.POST_NOTIFICATIONS
    ) == PackageManager.PERMISSION_GRANTED
    invoke.resolve(JSObject().put("granted", granted))
  }

  @Command
  fun notificationsEnabled(invoke: Invoke) {
    val granted = NotificationManagerCompat.from(activity).areNotificationsEnabled()
    invoke.resolve(JSObject().put("granted", granted))
  }
}
