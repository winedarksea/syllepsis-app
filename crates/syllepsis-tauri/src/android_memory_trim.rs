//! Releases memory when Android asks (`MainActivity.onTrimMemory`) and tracks whether the app is
//! in the foreground (`onStart`/`onStop`). Play's vitals cap anonymous RSS, and a backgrounded app
//! that keeps a whole book's search corpus, or a loaded embedding model, resident is first in
//! line to be killed.
//!
//! Only rebuildable state is dropped: derived caches rebuild from disk on the next search or graph
//! call, and local models reload on their next job. Notes, drafts and the open book are untouched.

use std::sync::OnceLock;

use tauri::{AppHandle, Manager};

use crate::state::{AppState, CacheScope};

/// Set once in setup; a trim that arrives before setup has nothing cached to release.
static APP_HANDLE_FOR_MEMORY_TRIM: OnceLock<AppHandle> = OnceLock::new();

pub fn install_memory_trim_handle(app_handle: &AppHandle) {
    let _ = APP_HANDLE_FOR_MEMORY_TRIM.set(app_handle.clone());
}

/// Runs `release` on its own thread: these are called on the Android main thread, and the cache
/// mutexes can be held for seconds by a rebuild.
fn release_off_main_thread(thread_name: &str, release: impl FnOnce(&AppState) + Send + 'static) {
    let Some(app_handle) = APP_HANDLE_FOR_MEMORY_TRIM.get().cloned() else {
        return;
    };
    let spawn_result = std::thread::Builder::new()
        .name(thread_name.into())
        .spawn(move || release(&app_handle.state::<AppState>()));
    if let Err(error) = spawn_result {
        tracing::warn!(%error, "memory trim: could not start release thread");
    }
}

/// Backgrounded and under pressure: drop derived caches and local models. Kotlin decides the trim
/// level that warrants this; Rust only releases.
#[no_mangle]
pub extern "system" fn Java_com_syllepsis_app_MainActivity_nativeReleaseMemoryCaches(
    _unowned_environment: jni::EnvUnowned<'_>,
    _activity: jni::objects::JObject<'_>,
) {
    release_off_main_thread("memory-trim", |state| {
        state.invalidate_derived_caches(CacheScope::All);
        state.local_ai.request_model_unload();
        tracing::info!("memory trim: released search and graph caches and local models");
    });
}

/// In use but the system is low on memory: drop only the local models, which reload on demand.
/// The caches stay, since the user is searching and browsing right now.
#[no_mangle]
pub extern "system" fn Java_com_syllepsis_app_MainActivity_nativeReleaseModelMemory(
    _unowned_environment: jni::EnvUnowned<'_>,
    _activity: jni::objects::JObject<'_>,
) {
    release_off_main_thread("memory-trim-models", |state| {
        state.local_ai.request_model_unload();
        tracing::info!("memory trim: released local models");
    });
}

/// Foreground (`onStart`) or background (`onStop`). Only flips a flag and wakes the lanes, so it
/// is cheap enough for the main thread; the lanes do the unloading.
#[no_mangle]
pub extern "system" fn Java_com_syllepsis_app_MainActivity_nativeSetAppVisible(
    _unowned_environment: jni::EnvUnowned<'_>,
    _activity: jni::objects::JObject<'_>,
    visible: jni::sys::jboolean,
) {
    if let Some(app_handle) = APP_HANDLE_FOR_MEMORY_TRIM.get() {
        app_handle
            .state::<AppState>()
            .local_ai
            .set_app_visible(visible);
    }
}
