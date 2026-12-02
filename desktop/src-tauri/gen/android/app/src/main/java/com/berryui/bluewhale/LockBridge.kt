package com.berryui.bluewhale

/**
 * Asks the Rust side to engage the application lock when the user leaves the
 * task. The lock closes the ledger and tells the interface to show its lock
 * screen.
 */
object LockBridge {
  init {
    System.loadLibrary("bluewhale_desktop_lib")
  }

  /** Engages the lock when the app lock is enabled. */
  @JvmStatic
  fun requestLock() {
    try {
      nativeLock()
    } catch (error: UnsatisfiedLinkError) {
      // The Rust side is not loaded yet; the next launch starts locked.
    }
  }

  @JvmStatic
  private external fun nativeLock()
}
