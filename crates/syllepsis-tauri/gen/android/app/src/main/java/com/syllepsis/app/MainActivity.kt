package com.syllepsis.app

import android.content.ComponentCallbacks2
import android.os.Bundle
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  private external fun nativeInitializeTlsVerifier(context: android.content.Context)
  private external fun nativeReleaseMemoryCaches()
  private external fun nativeReleaseModelMemory()
  private external fun nativeSetAppVisible(visible: Boolean)

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    nativeInitializeTlsVerifier(applicationContext)
  }

  // Visibility drives the local embedder on small phones: it pauses note jobs and unloads the
  // model while the app is in the background (local_ai runtime profile).
  override fun onStart() {
    super.onStart()
    nativeSetAppVisible(true)
  }

  override fun onStop() {
    nativeSetAppVisible(false)
    super.onStop()
  }

  // BACKGROUND, not UI_HIDDEN, for the caches: UI_HIDDEN fires on every app switch, and dropping
  // the search cache then would make the first search after each return rebuild it. (A hidden
  // app on a small phone already unloads its model through onStop.) Under pressure while in use
  // (RUNNING_LOW and up) only the local models go: they reload on their next job. The WebView
  // trims its own tile and image memory through Chromium's callbacks.
  @Suppress("DEPRECATION")
  override fun onTrimMemory(level: Int) {
    super.onTrimMemory(level)
    if (level >= ComponentCallbacks2.TRIM_MEMORY_BACKGROUND) {
      nativeReleaseMemoryCaches()
    } else if (level >= ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW &&
      level < ComponentCallbacks2.TRIM_MEMORY_UI_HIDDEN) {
      nativeReleaseModelMemory()
    }
  }
}
