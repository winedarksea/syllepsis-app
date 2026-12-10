//! Releases rebuildable in-memory caches when Android reports memory pressure on a backgrounded
//! app (`MainActivity.onTrimMemory`). Play's vitals cap anonymous RSS, and a backgrounded app that
//! keeps a whole book's search corpus resident is first in line to be killed.
//!
//! Only derived caches are dropped: they rebuild from disk on the next search or graph call (a
//! few seconds on a big book on a low-end phone). Notes, drafts and the open book are untouched.

use std::sync::OnceLock;

use tauri::{AppHandle, Manager};

use crate::state::{AppState, CacheScope};

/// Set once in setup; a trim that arrives before setup has nothing cached to release.
static APP_HANDLE_FOR_MEMORY_TRIM: OnceLock<AppHandle> = OnceLock::new();

pub fn install_memory_trim_handle(app_handle: &AppHandle) {
    let _ = APP_HANDLE_FOR_MEMORY_TRIM.set(app_handle.clone());
}

/// Kotlin decides the trim level that warrants this; Rust only releases. Runs on its own thread
/// because the cache mutexes can be held for seconds by a rebuild, and this is called on the
/// Android main thread.
#[no_mangle]
pub extern "system" fn Java_com_syllepsis_app_MainActivity_nativeReleaseMemoryCaches(
    _unowned_environment: jni::EnvUnowned<'_>,
    _activity: jni::objects::JObject<'_>,
) {
    let Some(app_handle) = APP_HANDLE_FOR_MEMORY_TRIM.get().cloned() else {
        return;
    };
    let spawn_result = std::thread::Builder::new()
        .name("memory-trim".into())
        .spawn(move || {
            app_handle
                .state::<AppState>()
                .invalidate_derived_caches(CacheScope::All);
            tracing::info!("memory trim: released search and graph caches");
        });
    if let Err(error) = spawn_result {
        tracing::warn!(%error, "memory trim: could not start release thread");
    }
}
