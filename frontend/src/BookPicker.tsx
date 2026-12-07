// First-launch screen: open a tracked book, add an existing folder, or start one of the
// create/import/cloud wizards.

import { useCallback, useEffect, useState } from 'react';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { useStore } from './lib/store';
import { api } from './lib/api';
import { Icon } from './components/Icon';
import { SettingsView } from './views/SettingsView';
import { CreateBookWizard, ImportBookWizard, WizardShell } from './bookWizards';
import { CloudBookWizard } from './CloudBookWizard';
import { usePlatformBooksFolder } from './lib/platformBooksFolder';
import honeybeeLogo from './assets/honeybee-logo.svg';
import type { BookInfo, TrackedBookInfo } from './types';

function missingBookFilesMessage(info: BookInfo): string {
  const missingFiles = info.open_warning?.missing_reserved_files.join(', ') ?? '';
  return `This folder is missing ${missingFiles}, so it may not be a Syllepsis book.`;
}

export function BookPicker() {
  const { setBook } = useStore();
  const [trackedBooks, setTrackedBooks] = useState<TrackedBookInfo[]>([]);
  const [loading, setLoading] = useState(true);
  const [busyPath, setBusyPath] = useState<string | null>(null);
  const [mode, setMode] = useState<'create' | 'import' | 'cloud' | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [showSettings, setShowSettings] = useState(false);
  // Phones have no folder picker, so "Add Existing Book" could only fail there.
  const platformBooksFolder = usePlatformBooksFolder(setError);

  const reloadTrackedBooks = useCallback(async () => {
    setLoading(true);
    try {
      setTrackedBooks(await api.listTrackedBooks());
      setError(null);
    } catch (error) {
      setError(String(error));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    reloadTrackedBooks();
  }, [reloadTrackedBooks]);

  // The workspace mounts on setBook and fetches the sidebar (categories included) itself; a
  // fetch here too was a second scan of every note file on every book open.
  const finishOpeningBook = useCallback(async (info: BookInfo) => {
    setBook(info);
  }, [setBook]);

  const openExistingPath = useCallback(async (path: string) => {
    setBusyPath(path);
    setError(null);
    let info: BookInfo;
    try {
      info = await api.openBook(path);
    } catch (error) {
      setError(String(error));
      setBusyPath(null);
      await reloadTrackedBooks();
      return;
    }
    const warning = info.open_warning;

    if (warning) {
      alert(`${missingBookFilesMessage(info)}\n\nOpening with in-memory defaults.`);
    }

    await finishOpeningBook(info);
  }, [finishOpeningBook, reloadTrackedBooks]);

  const handleAddExisting = useCallback(async () => {
    const selected = await openDialog({ directory: true, multiple: false, title: 'Add Existing Syllepsis Book' });
    if (!selected || typeof selected !== 'string') return;
    await openExistingPath(selected);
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
      alert(info.sync_notice);
    }
    await finishOpeningBook(info);
  }, [finishOpeningBook]);

  return (
    <div className="picker-root">
      <div className="picker-card">
        <button
          className="picker-settings-btn"
          onClick={() => setShowSettings(true)}
          title="Settings"
          aria-label="Settings"
        >
          <Icon name="settings" size={20} />
        </button>
        <img className="picker-logo" src={honeybeeLogo} alt="" />
        <h1 className="picker-title">Syllepsis</h1>
        <p className="picker-subtitle">Choose a local knowledge book.</p>
        {error && <div className="picker-error" onClick={() => setError(null)}>{error}</div>}

        <div className="tracked-books">
          {loading ? (
            <div className="picker-empty">Loading books...</div>
          ) : trackedBooks.length === 0 ? (
            <div className="picker-empty">No books are tracked on this device yet.</div>
          ) : (
            trackedBooks.map((book) => (
              <div key={book.path} className={`tracked-book-row ${book.available ? '' : 'unavailable'}`}>
                <button
                  className="tracked-book-main"
                  disabled={!book.available || busyPath === book.path}
                  onClick={() => openExistingPath(book.path)}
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
                  <button className="tracked-book-forget" onClick={() => handleForget(book.path)}>
                    Forget
                  </button>
                )}
              </div>
            ))
          )}
        </div>

        <div className="picker-actions">
          <button className="picker-btn picker-btn-primary" onClick={() => setMode('create')}>
            Create New Book
          </button>
          <button className="picker-btn picker-btn-secondary" onClick={() => setMode('import')}>
            Import Book
          </button>
          {platformBooksFolder === null && (
            <button className="picker-btn picker-btn-secondary" onClick={handleAddExisting}>
              Add Existing Book...
            </button>
          )}
          <button className="picker-btn picker-btn-secondary" onClick={() => setMode('cloud')}>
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
        <WizardShell title="Settings" onCancel={() => setShowSettings(false)}>
          <SettingsView launchMode />
        </WizardShell>
      )}
    </div>
  );
}
