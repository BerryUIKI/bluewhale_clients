package com.berryui.bluewhale

/**
 * Reports the activity lifecycle to the Rust side so the application lock can
 * close the ledger when the application leaves the foreground and reopen it
 * (with or without an authentication prompt) when it returns.
 */
object LockBridge {
  init {
    System.loadLibrary("bluewhale_desktop_lib")
  }

  /** Reports that the activity is no longer visible. */
  @JvmStatic
  fun requestBackground() {
    try {
      nativeBackground()
    } catch (error: UnsatisfiedLinkError) {
      // The Rust side is not loaded yet; the next launch starts locked.
    }
  }

  /** Reports that the activity is visible again. */
  @JvmStatic
  fun requestForeground() {
    try {
      nativeForeground()
    } catch (error: UnsatisfiedLinkError) {
      // Nothing to resume; the interface still reads its lock status.
    }
  }

  @JvmStatic
  private external fun nativeBackground()

  @JvmStatic
  private external fun nativeForeground()
}
