// First-launch screen: open a tracked book, add an existing folder, or start one of the
// create/import/cloud wizards.

import { useCallback, useEffect, useRef, useState } from 'react';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { useStore } from './lib/store';
import { api } from './lib/api';
import { Icon } from './components/Icon';
import { useDiscardGuardedClose } from './components/useDiscardGuardedClose';
import { SettingsView } from './views/SettingsView';
import { CreateBookWizard, ImportBookWizard, WizardShell } from './bookWizards';
import { CloudBookWizard } from './CloudBookWizard';
import { usePlatformBooksFolder } from './lib/platformBooksFolder';
import { showToast } from './lib/toastStore';
import honeybeeLogo from './assets/honeybee-logo.svg';
import type { BookInfo, TrackedBookInfo } from './types';

export const DISCARD_UNSAVED_SETTINGS_MESSAGE = 'Discard your unsaved settings changes?';

function missingBookFilesMessage(info: BookInfo): string {
  const missingFiles = info.open_warning?.missing_reserved_files.join(', ') ?? '';
  return `This folder is missing ${missingFiles}, so it may not be a Syllepsis book.`;
}

export function BookPicker() {
  const { setBook } = useStore();
  const [trackedBooks, setTrackedBooks] = useState<TrackedBookInfo[]>([]);
  const [loading, setLoading] = useState(true);
  const [listingError, setListingError] = useState<string | null>(null);
  const [openingBookName, setOpeningBookName] = useState<string | null>(null);
  const openingBook = useRef(false);
  const [mode, setMode] = useState<'create' | 'import' | 'cloud' | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [showSettings, setShowSettings] = useState(false);
  const [settingsDirty, setSettingsDirty] = useState(false);
  // Phones have no folder picker, so "Add Existing Book" could only fail there.
  const platformBooksFolder = usePlatformBooksFolder(setError);

  const reloadTrackedBooks = useCallback(async () => {
    setLoading(true);
    setListingError(null);
    try {
      setTrackedBooks(await api.listTrackedBooks());
    } catch (error) {
      setListingError(String(error));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    reloadTrackedBooks();
  }, [reloadTrackedBooks]);

  // Escape and Done both leave Settings; an unsaved section edit (e.g. device embedding policy)
  // would vanish with the sheet, so ask first.
  const closeSettings = useDiscardGuardedClose({
    hasUnsavedInput: settingsDirty,
    onClose: () => {
      setShowSettings(false);
      // SettingsView unmounts without reporting clean again; reset for the next open.
      setSettingsDirty(false);
    },
    discardMessage: DISCARD_UNSAVED_SETTINGS_MESSAGE,
  });

  // The workspace mounts on setBook and fetches the sidebar (categories included) itself; a
  // fetch here too was a second scan of every note file on every book open.
  const finishOpeningBook = useCallback(async (info: BookInfo) => {
    setBook(info);
  }, [setBook]);

  const openExistingPath = useCallback(async (path: string, name: string) => {
    if (openingBook.current) return;
    openingBook.current = true;
    setOpeningBookName(name);
    setError(null);
    try {
      const info = await api.openBook(path);
      if (info.open_warning) {
        // Sticky: the book opens anyway, and the user should see why it may look empty.
        showToast({ kind: 'info', sticky: true, message: `${missingBookFilesMessage(info)} Opening with in-memory defaults.` });
      }
      // Open-time maintenance the user must act on (e.g. a trash purge refused by a bad delay).
      if (info.sync_notice) {
        showToast({ kind: 'info', sticky: true, message: info.sync_notice });
      }
      await finishOpeningBook(info);
    } catch (error) {
      setError(String(error));
      await reloadTrackedBooks();
    } finally {
      openingBook.current = false;
      setOpeningBookName(null);
    }
  }, [finishOpeningBook, reloadTrackedBooks]);

  const handleAddExisting = useCallback(async () => {
    const selected = await openDialog({ directory: true, multiple: false, title: 'Add Existing Syllepsis Book' });
    if (!selected || typeof selected !== 'string') return;
    const folderName = selected.split(/[/\\]/).filter(Boolean).at(-1) ?? selected;
    await openExistingPath(selected, folderName);
  }, [openExistingPath]);

  const handleForget = useCallback(async (path: string) => {
    try {
      await api.forgetTrackedBook(path);
      await reloadTrackedBooks();
    } catch (error) {
      setError(String(error));
    }
  }, [reloadTrackedBooks]);

  const handleBookCreated = useCallback(async (info: BookInfo) => {
    if (info.sync_notice) {
      showToast({ kind: 'info', sticky: true, message: info.sync_notice });
    }
    await finishOpeningBook(info);
  }, [finishOpeningBook]);

  const isOpeningBook = openingBookName !== null;

  return (
    <div className="picker-root">
      <div className="picker-card">
        <button
          className="btn btn--ghost btn--icon picker-settings-btn"
          onClick={() => setShowSettings(true)}
          title="Settings"
          aria-label="Settings"
          disabled={isOpeningBook}
        >
          <Icon name="settings" size={20} />
        </button>
        <img className="picker-logo" src={honeybeeLogo} alt="" />
        <h1 className="picker-title">Syllepsis</h1>
        <p className="picker-subtitle" role="status">
          {isOpeningBook ? `Opening ${openingBookName}…` : 'Choose a local knowledge book.'}
        </p>
        {error && <div className="picker-error" onClick={() => setError(null)}>{error}</div>}

        <div className="tracked-books">
          {loading ? (
            <div className="picker-empty" role="status">Loading books…</div>
          ) : listingError ? (
            <div className="picker-empty">
              <p role="alert">Could not load books. {listingError}</p>
              <button type="button" className="btn picker-btn picker-retry" onClick={reloadTrackedBooks}>
                Retry
              </button>
            </div>
          ) : trackedBooks.length === 0 ? (
            <div className="picker-empty">No books are tracked on this device yet.</div>
          ) : (
            trackedBooks.map((book) => (
              <div key={book.path} className={`tracked-book-row ${book.available ? '' : 'unavailable'}`}>
                <button
                  className="tracked-book-main"
                  disabled={!book.available || isOpeningBook}
                  onClick={() => openExistingPath(book.path, book.name)}
                >
                  <span className="tracked-book-name">{book.name}</span>
                  <span className="tracked-book-path">{book.path}</span>
                  <span className="tracked-book-badges">
                    {book.git.is_repository && (
                      <span className="tracked-book-badge">Git{book.git.branch ? `: ${book.git.branch}` : ''}</span>
                    )}
                    {book.cloud.active_provider_display_name && (
                      <span className="tracked-book-badge">Cloud: {book.cloud.active_provider_display_name}</span>
                    )}
                    {!book.cloud.active_provider_display_name && book.cloud.known_provider_ids.length > 0 && (
                      <span className="tracked-book-badge">Cloud managed</span>
                    )}
                  </span>
                  {book.status && <span className="tracked-book-status">{book.status}</span>}
                </button>
                {!book.available && (
                  <button className="btn btn--sm tracked-book-forget" onClick={() => handleForget(book.path)} disabled={isOpeningBook}>
                    Forget
                  </button>
                )}
              </div>
            ))
          )}
        </div>

        <div className="picker-actions">
          <button className="btn btn--primary picker-btn" onClick={() => setMode('create')} disabled={isOpeningBook}>
            Create New Book
          </button>
          <button className="btn picker-btn" onClick={() => setMode('import')} disabled={isOpeningBook}>
            Import Book
          </button>
          {platformBooksFolder === null && (
            <button className="btn picker-btn" onClick={handleAddExisting} disabled={isOpeningBook}>
              Add Existing Book...
            </button>
          )}
          <button className="btn picker-btn" onClick={() => setMode('cloud')} disabled={isOpeningBook}>
            Load from Cloud
          </button>
        </div>
      </div>

      {mode === 'create' && (
        <CreateBookWizard
          onCancel={() => setMode(null)}
          onCreated={handleBookCreated}
          onError={setError}
        />
      )}

      {mode === 'import' && (
        <ImportBookWizard
          onCancel={() => setMode(null)}
          onCreated={handleBookCreated}
          onError={setError}
        />
      )}

      {mode === 'cloud' && (
        <CloudBookWizard
          onCancel={() => setMode(null)}
          onCreated={handleBookCreated}
          onError={setError}
        />
      )}

      {showSettings && (
        <WizardShell
          title="Settings"
          className="sv-launch"
          onCancel={closeSettings}
          actions={<button type="button" className="btn btn--primary" onClick={closeSettings}>Done</button>}
        >
          <SettingsView launchMode onDirtyChange={setSettingsDirty} />
        </WizardShell>
      )}
    </div>
  );
}
