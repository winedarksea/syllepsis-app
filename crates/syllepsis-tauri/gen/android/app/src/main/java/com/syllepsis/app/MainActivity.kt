package com.syllepsis.app

import android.content.ComponentCallbacks2
import android.os.Bundle
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  private external fun nativeInitializeTlsVerifier(context: android.content.Context)
  private external fun nativeReleaseMemoryCaches()

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    nativeInitializeTlsVerifier(applicationContext)
  }

  // BACKGROUND, not UI_HIDDEN: UI_HIDDEN fires on every app switch, and dropping the search cache
  // then would make the first search after each return rebuild it. The WebView trims its own
  // tile and image memory through Chromium's callbacks.
  override fun onTrimMemory(level: Int) {
    super.onTrimMemory(level)
    if (level >= ComponentCallbacks2.TRIM_MEMORY_BACKGROUND) {
      nativeReleaseMemoryCaches()
    }
  }
}
