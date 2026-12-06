//! Commands for PIN-locked notes (privacy-security.md "PIN-Locked Notes").
//!
//! The book-wide keycheck and per-note lock/unlock hygiene live in `syllepsis_core::app::pinlock`;
//! this module owns what's inherently process/UI state: the in-memory [`crate::pin_session`] (which
//! key, if any, is currently held) and the OS-keychain "remember on this device" vault entry.

use std::time::{Duration, SystemTime};

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use syllepsis_core::app::dto::NoteDto;
use syllepsis_core::app::pinlock as app;
use syllepsis_core::pinlock::BookKey;
use syllepsis_core::storage::{Book, NoteStore};

use crate::book_lock::{lock_book, with_book};
use crate::commands::publish::refresh_git_exclusion_after_flag_change;
use crate::pin_session::PinSession;
use crate::secrets::{KeyringVaultStore, StoredBookKey, VaultStore};
use crate::state::AppState;

/// Event emitted whenever the session's unlocked/locked state changes (unlock, manual lock, idle
/// auto-relock, PIN change/removal) so the UI can refresh without polling.
pub const PIN_SESSION_EVENT: &str = "pin-session-changed";

fn emit_session_changed(app: &AppHandle) {
    let _ = app.emit(PIN_SESSION_EVENT, ());
}

const RELOCK_POLL_INTERVAL: Duration = Duration::from_secs(30);

/// Background poll started once from `lib.rs` setup: relocks an idle session past the book's
/// configured `pin_idle_relock_minutes` and notifies the UI. A book with no PIN configured (or no
/// book open at all) is simply never unlocked, so this is a no-op until the user actually unlocks.
pub fn start_pin_session_relock_poll(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(RELOCK_POLL_INTERVAL);
        let state = app.state::<AppState>();
        let open_book = {
            let guard = lock_book(&state.book);
            guard.as_ref().map(|book| {
                (
                    book.metadata.book_id.clone(),
                    book.config.privacy.pin_idle_relock_minutes,
                )
            })
        };
        let relocked = {
            let mut session = state.pin_session.lock().unwrap();
            // A session left over from a closed/deleted/switched book is cleared here even if
            // no command touches it, so its key does not sit in memory indefinitely.
            let forgot_stale_session =
                session.forget_unless_bound_to(open_book.as_ref().map(|(id, _)| id.as_str()));
            let relocked_idle = open_book.as_ref().is_some_and(|(_, idle_minutes)| {
                session.relock_if_idle(SystemTime::now(), *idle_minutes)
            });
            forgot_stale_session || relocked_idle
        };
        if relocked {
            emit_session_changed(&app);
        }
    });
}

/// Everything the settings card / unlock modal need to render.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PinLockStatus {
    pub configured: bool,
    pub hint: Option<String>,
    pub unlocked: bool,
    pub idle_relock_minutes: u32,
    /// Whether "unlock with device credential" is available for this book on this device.
    pub remembered_key_available: bool,
}

fn status(state: &AppState) -> Result<PinLockStatus, String> {
    let mut store = KeyringVaultStore::new();
    status_with_vault_store(state, &mut store)
}

/// `status` with the vault store injected so tests can count keychain reads. The process cache in
/// `state` means only the first call of the session actually reads the OS keychain.
fn status_with_vault_store(
    state: &AppState,
    store: &mut impl VaultStore,
) -> Result<PinLockStatus, String> {
    with_book!(state, book, {
        let remembered_key_available = {
            let mut vault = state.secrets_vault_cache.lock().unwrap();
            vault
                .read_pinlock_key(store, &book.metadata.book_id)?
                .is_some()
        };
        Ok(PinLockStatus {
            configured: app::is_pin_configured(book),
            hint: app::pin_hint(book).map_err(|e| e.to_string())?,
            unlocked: state
                .pin_session
                .lock()
                .unwrap()
                .is_unlocked_for_book(&book.metadata.book_id),
            idle_relock_minutes: book.config.privacy.pin_idle_relock_minutes,
            remembered_key_available,
        })
    })
}

/// The session's current status (for the settings card and the unlock modal).
#[tauri::command]
pub fn get_pin_lock_status(state: State<AppState>) -> Result<PinLockStatus, String> {
    status(&state)
}

/// Set the book's PIN for the first time.
///
/// The Argon2id derivation behind [`app::set_book_pin`] is deliberately expensive (tens to a
/// couple hundred milliseconds), and Tauri's synchronous IPC handlers run on the same thread that
/// pumps the webview's message loop — so running it inline would visibly freeze the UI for that
/// long. `spawn_blocking` moves it onto a dedicated thread-pool thread instead.
#[tauri::command]
pub async fn set_book_pin(
    app: AppHandle,
    pin: String,
    hint: Option<String>,
) -> Result<PinLockStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let (key, book_id) = with_book!(state, book, {
            let key = app::set_book_pin(book, &pin, hint).map_err(|e| e.to_string())?;
            Ok::<_, String>((key, book.metadata.book_id.clone()))
        })?;
        state
            .pin_session
            .lock()
            .unwrap()
            .unlock(key, book_id, SystemTime::now());
        emit_session_changed(&app);
        status(&state)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Verify `pin` and unlock the session, optionally remembering the key on this device.
///
/// See [`set_book_pin`] for why the Argon2id-driven work runs via `spawn_blocking` rather than
/// inline on the IPC thread.
#[tauri::command]
pub async fn unlock_book(
    app: AppHandle,
    pin: String,
    remember: bool,
) -> Result<PinLockStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let (key, book_id) = with_book!(state, book, {
            let key = app::unlock_book(book, &pin).map_err(|e| e.to_string())?;
            Ok::<_, String>((key, book.metadata.book_id.clone()))
        })?;
        if remember {
            remember_key(&state, &book_id, &key)?;
        }
        state
            .pin_session
            .lock()
            .unwrap()
            .unlock(key, book_id, SystemTime::now());
        emit_session_changed(&app);
        status(&state)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Unlock using a previously-remembered device key (desktop only — see
/// [`crate::secrets::StoredBookKey`]). The caller (frontend) is responsible for gating this behind
/// an OS biometric/device-credential prompt (`tauri-plugin-biometric`) before invoking it; this
/// command's own job is just validating the remembered key still matches the book's current
/// keycheck (it won't if the PIN was since changed/removed elsewhere).
#[tauri::command]
pub fn unlock_book_with_device_credential(
    app: AppHandle,
    state: State<AppState>,
) -> Result<PinLockStatus, String> {
    let book_id = with_book!(state, book, {
        Ok::<_, String>(book.metadata.book_id.clone())
    })?;
    let stored = {
        let mut store = KeyringVaultStore::new();
        let mut vault = state.secrets_vault_cache.lock().unwrap();
        vault.read_pinlock_key(&mut store, &book_id)?
    }
    .ok_or_else(|| "no remembered key for this book on this device".to_string())?;

    let key_bytes: [u8; 32] = B64
        .decode(&stored.key_b64)
        .map_err(|e| format!("corrupt remembered key: {e}"))?
        .try_into()
        .map_err(|_| "corrupt remembered key: wrong length".to_string())?;
    let key = BookKey::new(key_bytes, stored.key_id.clone());

    with_book!(state, book, {
        if book.metadata.book_id != book_id {
            return Err("the open book changed while unlocking".to_string());
        }
        // Finishing an interrupted PIN change needs a PIN (it recovers both keys from it).
        if syllepsis_core::pinlock::has_interrupted_rotation(book) {
            return Err(
                "an interrupted PIN change must be finished: unlock with your PIN".to_string(),
            );
        }
        let current =
            syllepsis_core::pinlock::load_pinlock(&book.root).map_err(|e| e.to_string())?;
        if current.key_id != stored.key_id {
            return Err("the book's PIN changed; the remembered key is stale".to_string());
        }
        Ok::<(), String>(())
    })?;

    state
        .pin_session
        .lock()
        .unwrap()
        .unlock(key, book_id, SystemTime::now());
    emit_session_changed(&app);
    status(&state)
}

fn remember_key(state: &AppState, book_id: &str, key: &BookKey) -> Result<(), String> {
    let mut store = KeyringVaultStore::new();
    let mut vault = state.secrets_vault_cache.lock().unwrap();
    vault.write_pinlock_key(
        &mut store,
        book_id,
        StoredBookKey {
            key_b64: B64.encode(key.expose_for_vault_storage()),
            key_id: key.key_id().to_string(),
        },
    )
}

fn forget_remembered_key(state: &AppState, book_id: &str) -> Result<(), String> {
    let mut store = KeyringVaultStore::new();
    let mut vault = state.secrets_vault_cache.lock().unwrap();
    vault.delete_pinlock_key(&mut store, book_id)
}

/// Manually relock the session (the explicit "Lock now" button).
#[tauri::command]
pub fn lock_book_now(app: AppHandle, state: State<AppState>) -> Result<PinLockStatus, String> {
    state.pin_session.lock().unwrap().lock();
    emit_session_changed(&app);
    status(&state)
}

/// Result of [`change_book_pin`]: the usual status plus the ids of locked notes whose unreadable
/// body was re-encrypted from an older plaintext copy (the UI should ask the user to check them).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PinChangeStatus {
    #[serde(flatten)]
    pub status: PinLockStatus,
    pub notes_recovered_from_stale_base: Vec<String>,
}

/// Change the book's PIN (requires the old one). Re-encrypts every locked note under the new key
/// and drops any remembered device key, since it no longer matches.
///
/// See [`set_book_pin`] for why the Argon2id-driven work runs via `spawn_blocking` rather than
/// inline on the IPC thread — this one derives keys for *both* the old and new PIN.
#[tauri::command]
pub async fn change_book_pin(
    app: AppHandle,
    old_pin: String,
    new_pin: String,
    hint: Option<String>,
) -> Result<PinChangeStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let (outcome, book_id) = with_book!(state, book, {
            let outcome =
                app::change_book_pin(book, &old_pin, &new_pin, hint).map_err(|e| e.to_string())?;
            Ok::<_, String>((outcome, book.metadata.book_id.clone()))
        })?;
        let _ = forget_remembered_key(&state, &book_id);
        state
            .pin_session
            .lock()
            .unwrap()
            .unlock(outcome.new_key, book_id, SystemTime::now());
        emit_session_changed(&app);
        Ok(PinChangeStatus {
            status: status(&state)?,
            notes_recovered_from_stale_base: outcome.notes_recovered_from_stale_base,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Remove the book's PIN entirely (requires the current PIN): every locked note is decrypted back
/// to plaintext, the keycheck is deleted, and any remembered device key is forgotten.
///
/// See [`set_book_pin`] for why the Argon2id-driven work runs via `spawn_blocking` rather than
/// inline on the IPC thread.
#[tauri::command]
pub async fn remove_book_pin(app: AppHandle, pin: String) -> Result<PinLockStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let book_id = with_book!(state, book, {
            let key = app::unlock_book(book, &pin).map_err(|e| e.to_string())?;
            app::remove_book_pin(book, &key).map_err(|e| e.to_string())?;
            // Every note is publishable again: keep the git exclusion in step.
            refresh_git_exclusion_after_flag_change(book)?;
            Ok::<_, String>(book.metadata.book_id.clone())
        })?;
        let _ = forget_remembered_key(&state, &book_id);
        state.pin_session.lock().unwrap().lock();
        emit_session_changed(&app);
        status(&state)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Update the PIN hint without changing the PIN.
#[tauri::command]
pub fn set_pin_hint(state: State<AppState>, hint: Option<String>) -> Result<PinLockStatus, String> {
    with_book!(state, book, {
        app::set_pin_hint(book, hint).map_err(|e| e.to_string())
    })?;
    status(&state)
}

/// Decrypt-on-read at the tauri boundary: the one sanctioned bypass of `NoteDto::from_note`'s
/// fail-safe blanking. If `dto` isn't PIN-locked, or the session has no key, it's returned
/// unchanged (still blanked when locked — core itself never leaks past that). A decrypt failure
/// (tampered/foreign-key ciphertext) also falls back to the blanked DTO rather than erroring the
/// whole read — the affected note simply keeps showing its locked placeholder. A body restored
/// from an older plaintext copy is flagged (`body_recovered_from_stale_copy`) so the UI can warn
/// before an edit re-encrypts it.
///
/// Touches the session's idle clock on a successful decrypt: viewing/editing unlocked content is
/// activity, same as the explicit note commands. A session bound to another book is cleared here.
pub fn present(book: &Book, dto: NoteDto, session: &mut PinSession) -> NoteDto {
    if !dto.pin_locked {
        return dto;
    }
    let Some(key) = session.key_for_book(&book.metadata.book_id).cloned() else {
        return dto;
    };
    let Ok(note_id) = syllepsis_core::id::NoteId::parse(&dto.id) else {
        return dto;
    };
    let Ok(note) = book.store.read_note(&note_id) else {
        return dto;
    };
    match app::decrypt_note_reporting_recovery(book, &note, &key) {
        Ok(decrypted) => {
            session.touch(SystemTime::now());
            let mut presented =
                NoteDto::from_decrypted(&note, decrypted.note.summary, decrypted.note.body);
            presented.body_recovered_from_stale_copy = decrypted.recovered_from_stale_base;
            presented
        }
        Err(_) => dto,
    }
}

/// Lock or unlock a single note. Requires a session unlocked for *this* book (a typed error the
/// frontend maps to the unlock modal otherwise). The result serializes as the note's `NoteDto`
/// plus `recovered_from_stale_base` (show a "check this note" notice when true) and
/// `commentary_objects_transitioned`.
#[tauri::command]
pub fn set_note_pin_locked(
    state: State<AppState>,
    id: String,
    locked: bool,
) -> Result<app::PinLockTransitionResult, String> {
    set_note_pin_locked_with_state(&state, &id, locked)
}

pub(crate) fn set_note_pin_locked_with_state(
    state: &AppState,
    id: &str,
    locked: bool,
) -> Result<app::PinLockTransitionResult, String> {
    with_book!(state, book, {
        let key = state
            .pin_session
            .lock()
            .unwrap()
            .key_for_book(&book.metadata.book_id)
            .cloned()
            .ok_or_else(|| "book is locked".to_string())?;
        let mut result =
            app::set_note_pin_locked(book, id, locked, &key).map_err(|e| e.to_string())?;
        state.invalidate_graph_corpus();
        // A locked note is withheld from a git publish, so the managed `.gitignore` block must
        // follow every lock state change (as it does every exclude/private flag change).
        refresh_git_exclusion_after_flag_change(book)?;
        // `app::set_note_pin_locked` always returns the fail-safe blanked DTO (`NoteDto::from_note`).
        // That's correct on its own, but the session right here already holds the key that just did
        // the encrypting, so without `present()` the editor would flip straight to its "locked"
        // placeholder immediately after the user locks a note, even though they can still see it.
        let mut session = state.pin_session.lock().unwrap();
        result.note = present(book, result.note, &mut session);
        Ok(result)
    })
}

#[cfg(test)]
#[path = "tests_pinlock_session.rs"]
mod tests_session;

#[cfg(test)]
#[path = "tests_pinlock_recovery_and_git.rs"]
mod tests_recovery_and_git;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::test_support::MemoryVaultStore;
    use syllepsis_core::app::commands::{create_note, update_note};
    use syllepsis_core::model::ObjectType;

    fn book() -> (tempfile::TempDir, Book) {
        let dir = tempfile::tempdir().unwrap();
        let book = Book::create(dir.path(), "Test").unwrap();
        (dir, book)
    }

    fn locked_note(book: &Book) -> String {
        let key = app::set_book_pin(book, "1234", None).unwrap();
        let mut dto = create_note(book, ObjectType::Note, "Diary", None).unwrap();
        dto.body = "secret content".to_string();
        let saved = update_note(book, dto).unwrap();
        app::set_note_pin_locked(book, &saved.id, true, &key).unwrap();
        saved.id
    }

    #[test]
    fn present_returns_blanked_dto_when_session_is_locked() {
        let (_d, book) = book();
        let id = locked_note(&book);
        let dto = syllepsis_core::app::commands::get_note(&book, &id).unwrap();
        assert!(dto.pin_locked && !dto.unlocked && dto.body.is_empty());

        let mut session = PinSession::new();
        let presented = present(&book, dto, &mut session);
        assert!(presented.pin_locked);
        assert!(!presented.unlocked);
        assert!(presented.body.is_empty());
    }

    #[test]
    fn present_decrypts_and_touches_session_when_unlocked() {
        let (_d, book) = book();
        let id = locked_note(&book);
        let dto = syllepsis_core::app::commands::get_note(&book, &id).unwrap();

        let mut session = PinSession::new();
        let keycheck = syllepsis_core::pinlock::load_pinlock(&book.root).unwrap();
        let key = syllepsis_core::pinlock::keycheck::derive_key(&keycheck, "1234").unwrap();
        session.unlock(key, book.metadata.book_id.clone(), SystemTime::UNIX_EPOCH);

        let presented = present(&book, dto, &mut session);
        assert!(presented.pin_locked);
        assert!(presented.unlocked);
        assert_eq!(presented.body, "secret content");
        // Viewing decrypted content is activity: the idle clock moved off the unlock instant.
        assert!(!session.relock_if_idle(SystemTime::UNIX_EPOCH, 0));
    }

    #[test]
    fn present_falls_back_to_blanked_on_wrong_key() {
        let (_d, book) = book();
        let id = locked_note(&book);
        let dto = syllepsis_core::app::commands::get_note(&book, &id).unwrap();

        let mut session = PinSession::new();
        session.unlock(
            BookKey::new([9u8; 32], "wrongkey".to_string()),
            book.metadata.book_id.clone(),
            SystemTime::now(),
        );

        let presented = present(&book, dto, &mut session);
        assert!(!presented.unlocked);
        assert!(presented.body.is_empty());
    }

    #[test]
    fn repeated_status_reads_touch_the_vault_store_at_most_once() {
        let (_dir, book) = book();
        let state = AppState::new();
        *lock_book(&state.book) = Some(book);
        let mut store = MemoryVaultStore::default();

        let first = status_with_vault_store(&state, &mut store).unwrap();
        let reads_after_first_status = store.vault_get_count();
        for _ in 0..3 {
            status_with_vault_store(&state, &mut store).unwrap();
        }

        assert!(!first.remembered_key_available);
        // The status card is polled on every settings render; only the cold call may read the vault.
        assert!(reads_after_first_status <= 1);
        assert_eq!(store.vault_get_count(), reads_after_first_status);
    }

    #[test]
    fn remembered_key_written_through_the_cache_is_visible_to_the_next_status_read() {
        let (_dir, book) = book();
        let key = app::set_book_pin(&book, "1234", None).unwrap();
        let book_id = book.metadata.book_id.clone();
        let state = AppState::new();
        *lock_book(&state.book) = Some(book);
        let mut store = MemoryVaultStore::default();
        status_with_vault_store(&state, &mut store).unwrap();

        {
            let mut vault = state.secrets_vault_cache.lock().unwrap();
            vault
                .write_pinlock_key(
                    &mut store,
                    &book_id,
                    StoredBookKey {
                        key_b64: B64.encode(key.expose_for_vault_storage()),
                        key_id: key.key_id().to_string(),
                    },
                )
                .unwrap();
        }
        let reads_after_write = store.vault_get_count();
        let status = status_with_vault_store(&state, &mut store).unwrap();

        assert!(status.remembered_key_available);
        assert_eq!(store.vault_get_count(), reads_after_write);
    }

    #[test]
    fn present_is_a_noop_for_unlocked_notes() {
        let (_d, book) = book();
        let dto = create_note(&book, ObjectType::Note, "Plain", None).unwrap();
        let mut session = PinSession::new();
        let presented = present(&book, dto.clone(), &mut session);
        assert_eq!(presented, dto);
    }
}
