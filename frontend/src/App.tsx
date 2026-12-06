import { useCallback, useEffect, useState } from 'react';
import type { CSSProperties, FormEvent, ReactNode } from 'react';
import { open as openDialog, ask } from '@tauri-apps/plugin-dialog';
import { checkForUpdateOnStartup, installUpdate } from './lib/updater';
import { openUrl } from '@tauri-apps/plugin-opener';
import { listen } from '@tauri-apps/api/event';
import { useStore } from './lib/store';
import { api } from './lib/api';
import { Sidebar } from './components/Sidebar';
import { BookView } from './views/BookView';
import { UnsortedQueue } from './views/UnsortedQueue';
import { CategoryView } from './views/CategoryView';
import { SearchView } from './views/SearchView';
import { GraphView } from './views/GraphView';
import { WorldView } from './views/WorldView';
import { PrivacyView } from './views/PrivacyView';
import { TrashView } from './views/TrashView';
import { PacksView } from './views/PacksView';
import { TextImportView } from './views/text-import/TextImportView';
import { Diagnostics } from './views/Diagnostics';
import { StatsView } from './views/StatsView';
import { StyleCardsView } from './views/StyleCardsView';
import { SettingsView } from './views/SettingsView';
import { Editor } from './editor/Editor';
import { Icon } from './components/Icon';
import { LlmJobTray } from './components/LlmJobTray';
import { UnlockPinModal } from './components/UnlockPinModal';
import { UnsavedEditNotice } from './editor/unsavedEditRecovery';
import { WorkspaceNoticeBanner } from './WorkspaceNoticeBanner';
import { usePinLockStore, startPinLockListener } from './lib/pinLock';
import { resolveThemeVars, resolveThemeStyle } from './theme/themes';
import honeybeeLogo from './assets/honeybee-logo.svg';
import type {
  BookInfo, TrackedBookInfo, ClassificationKind, ObjectType,
  CloudBookSummary, CloudSyncProviderDescriptor, CloudSyncProviderStatus, UnreadableCloudBookEntry,
  NoteLoadIssue,
} from './types';
import './App.css';

const PACK_FILTER = [{ name: 'Syllepsis pack', extensions: ['synpack.json', 'json'] }];

function missingBookFilesMessage(info: BookInfo): string {
  const missingFiles = info.open_warning?.missing_reserved_files.join(', ') ?? '';
  return `This folder is missing ${missingFiles}, so it may not be a Syllepsis book.`;
}

// ──────────────────────────────────────────────
// First-launch screen: open or create a book
// ──────────────────────────────────────────────
function BookPicker() {
  const { setBook, setCategories } = useStore();
  const [trackedBooks, setTrackedBooks] = useState<TrackedBookInfo[]>([]);
  const [loading, setLoading] = useState(true);
  const [busyPath, setBusyPath] = useState<string | null>(null);
  const [mode, setMode] = useState<'create' | 'import' | 'cloud' | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [showSettings, setShowSettings] = useState(false);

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

  const finishOpeningBook = useCallback(async (info: BookInfo) => {
    setBook(info);
    const cats = await api.allCategories();
    setCategories(cats);
  }, [setBook, setCategories]);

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
          <button className="picker-btn picker-btn-secondary" onClick={handleAddExisting}>
            Add Existing Book...
          </button>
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

interface BookWizardProps {
  onCancel: () => void;
  onCreated: (info: BookInfo) => Promise<void>;
  onError: (message: string) => void;
}

function CreateBookWizard({ onCancel, onCreated, onError }: BookWizardProps) {
  const [name, setName] = useState('');
  const [language, setLanguage] = useState('en');
  const [location, setLocation] = useState('');
  const [parentPath, setParentPath] = useState('');
  const [busy, setBusy] = useState(false);

  const chooseParent = useCallback(async () => {
    const selected = await openDialog({
      directory: true,
      multiple: false,
      title: 'Choose where to create the new book folder',
    });
    if (selected && typeof selected === 'string') setParentPath(selected);
  }, []);

  const submit = useCallback(async (event: FormEvent) => {
    event.preventDefault();
    if (!name.trim() || !parentPath) return;
    setBusy(true);
    try {
      const info = await api.createBookInParent(
        parentPath,
        name.trim(),
        language.trim() || undefined,
        location.trim() || undefined,
      );
      await onCreated(info);
    } catch (error) {
      onError(String(error));
      setBusy(false);
    }
  }, [language, location, name, onCreated, onError, parentPath]);

  return (
    <WizardShell title="Create New Book" onCancel={onCancel}>
      <form className="wizard-form" onSubmit={submit}>
        <label className="wizard-field">
          <span>Book name</span>
          <input value={name} onChange={(event) => setName(event.target.value)} autoFocus />
        </label>
        <label className="wizard-field">
          <span>Primary language</span>
          <input value={language} onChange={(event) => setLanguage(event.target.value)} />
        </label>
        <label className="wizard-field">
          <span>Default location (optional)</span>
          <input
            value={location}
            onChange={(event) => setLocation(event.target.value)}
            placeholder={'e.g. "London" or "51.5,-0.13"'}
          />
          <span className="wizard-hint">
            A place name or coordinates used to pin notes on a map — not where the book is saved.
          </span>
        </label>
        <label className="wizard-field">
          <span>Parent folder</span>
          <div className="path-picker">
            <input value={parentPath} readOnly placeholder="Choose a folder" />
            <button type="button" className="picker-btn picker-btn-secondary" onClick={chooseParent}>
              Choose...
            </button>
          </div>
        </label>
        <div className="wizard-actions">
          <button type="button" className="picker-btn picker-btn-secondary" onClick={onCancel}>
            Cancel
          </button>
          <button type="submit" className="picker-btn picker-btn-primary" disabled={busy || !name.trim() || !parentPath}>
            Create Book
          </button>
        </div>
      </form>
    </WizardShell>
  );
}

function ImportBookWizard({ onCancel, onCreated, onError }: BookWizardProps) {
  const [packPath, setPackPath] = useState('');
  const [parentPath, setParentPath] = useState('');
  const [bookName, setBookName] = useState('');
  const [busy, setBusy] = useState(false);

  const choosePack = useCallback(async () => {
    const selected = await openDialog({
      multiple: false,
      title: 'Choose exported book pack',
      filters: PACK_FILTER,
    });
    if (!selected || typeof selected !== 'string') return;
    setBusy(true);
    try {
      const manifest = await api.readPackManifest(selected);
      setPackPath(selected);
      setBookName((currentName) => currentName.trim() || manifest.name);
    } catch (error) {
      onError(String(error));
    } finally {
      setBusy(false);
    }
  }, [onError]);

  const chooseParent = useCallback(async () => {
    const selected = await openDialog({
      directory: true,
      multiple: false,
      title: 'Choose where to create the imported book folder',
    });
    if (selected && typeof selected === 'string') setParentPath(selected);
  }, []);

  const submit = useCallback(async (event: FormEvent) => {
    event.preventDefault();
    if (!packPath || !parentPath || !bookName.trim()) return;
    setBusy(true);
    try {
      const info = await api.importPackAsBook(packPath, parentPath, bookName.trim());
      await onCreated(info);
    } catch (error) {
      onError(String(error));
      setBusy(false);
    }
  }, [bookName, onCreated, onError, packPath, parentPath]);

  return (
    <WizardShell title="Import Book" onCancel={onCancel}>
      <form className="wizard-form" onSubmit={submit}>
        <label className="wizard-field">
          <span>Pack file</span>
          <div className="path-picker">
            <input value={packPath} readOnly placeholder="Choose a .synpack.json file" />
            <button type="button" className="picker-btn picker-btn-secondary" onClick={choosePack}>
              Choose...
            </button>
          </div>
        </label>
        <label className="wizard-field">
          <span>Book name</span>
          <input value={bookName} onChange={(event) => setBookName(event.target.value)} />
        </label>
        <label className="wizard-field">
          <span>Parent folder</span>
          <div className="path-picker">
            <input value={parentPath} readOnly placeholder="Choose a folder" />
            <button type="button" className="picker-btn picker-btn-secondary" onClick={chooseParent}>
              Choose...
            </button>
          </div>
        </label>
        <div className="wizard-actions">
          <button type="button" className="picker-btn picker-btn-secondary" onClick={onCancel}>
            Cancel
          </button>
          <button type="submit" className="picker-btn picker-btn-primary" disabled={busy || !packPath || !parentPath || !bookName.trim()}>
            Import Book
          </button>
        </div>
      </form>
    </WizardShell>
  );
}

function CloudBookWizard({ onCancel, onCreated, onError }: BookWizardProps) {
  const [providers, setProviders] = useState<CloudSyncProviderDescriptor[]>([]);
  const [statuses, setStatuses] = useState<CloudSyncProviderStatus[]>([]);
  const [books, setBooks] = useState<CloudBookSummary[]>([]);
  const [unreadableBooks, setUnreadableBooks] = useState<UnreadableCloudBookEntry[]>([]);
  const [selectedProvider, setSelectedProvider] = useState('');
  const [parentPath, setParentPath] = useState('');
  const [busy, setBusy] = useState<string | null>(null);
  const [loadingBooks, setLoadingBooks] = useState(false);

  const reloadProviders = useCallback(async () => {
    const [nextProviders, nextStatuses] = await Promise.all([
      api.cloudSyncProviderDescriptors(),
      api.cloudSyncProviderStatuses(),
    ]);
    setProviders(nextProviders);
    setStatuses(nextStatuses);
    setSelectedProvider((current) => current || nextProviders[0]?.provider || '');
  }, []);

  useEffect(() => {
    reloadProviders().catch((error) => onError(String(error)));
  }, [onError, reloadProviders]);

  useEffect(() => {
    let unlistenCompleted: (() => void) | undefined;
    let unlistenFailed: (() => void) | undefined;
    let disposed = false;

    Promise.all([
      listen<CloudSyncProviderStatus>('cloud-sync://oauth-completed', (event) => {
        setStatuses((current) => upsertCloudStatus(current, event.payload));
        setSelectedProvider(event.payload.provider);
        setBusy(null);
      }),
      listen<string>('cloud-sync://oauth-failed', (event) => {
        setBusy(null);
        onError(event.payload);
      }),
    ]).then(([completed, failed]) => {
      if (disposed) {
        completed();
        failed();
        return;
      }
      unlistenCompleted = completed;
      unlistenFailed = failed;
    }).catch((error) => onError(String(error)));

    return () => {
      disposed = true;
      unlistenCompleted?.();
      unlistenFailed?.();
    };
  }, [onError]);

  const selectedStatus = statuses.find((status) => status.provider === selectedProvider);
  const selectedDescriptor = providers.find((provider) => provider.provider === selectedProvider);

  const loadBooks = useCallback(async () => {
    if (!selectedProvider || !selectedStatus?.connected) {
      setBooks([]);
      setUnreadableBooks([]);
      return;
    }
    setLoadingBooks(true);
    try {
      const listing = await api.listCloudBooks(selectedProvider);
      setBooks(listing.books);
      setUnreadableBooks(listing.unreadable_entries);
    } catch (error) {
      onError(String(error));
      setBooks([]);
      setUnreadableBooks([]);
    } finally {
      setLoadingBooks(false);
    }
  }, [onError, selectedProvider, selectedStatus?.connected]);

  useEffect(() => {
    loadBooks();
  }, [loadBooks]);

  const connect = useCallback(async () => {
    if (!selectedProvider) return;
    setBusy(selectedProvider);
    try {
      const start = await api.connectCloudSyncProvider(selectedProvider);
      await openUrl(start.auth_url);
    } catch (error) {
      setBusy(null);
      onError(String(error));
    }
  }, [onError, selectedProvider]);

  const chooseParent = useCallback(async () => {
    const selected = await openDialog({
      directory: true,
      multiple: false,
      title: 'Choose where to save the cloud notebook locally',
    });
    if (selected && typeof selected === 'string') setParentPath(selected);
  }, []);

  const openCloudBook = useCallback(async (book: CloudBookSummary) => {
    if (!selectedProvider || !parentPath) return;
    setBusy(book.book_id);
    try {
      const info = await api.openCloudBook(
        selectedProvider,
        book.book_id,
        book.remote_root,
        book.layout,
        parentPath,
      );
      await onCreated(info);
    } catch (error) {
      setBusy(null);
      onError(String(error));
    }
  }, [onCreated, onError, parentPath, selectedProvider]);

  return (
    <WizardShell title="Load from Cloud" onCancel={onCancel}>
      <div className="wizard-form">
        <label className="wizard-field">
          <span>Cloud provider</span>
          <select
            className="wizard-input"
            value={selectedProvider}
            onChange={(event) => setSelectedProvider(event.target.value)}
          >
            {providers.map((provider) => (
              <option key={provider.provider} value={provider.provider}>{provider.display_name}</option>
            ))}
          </select>
        </label>

        <div className="cloud-load-status">
          <span>{selectedDescriptor?.display_name ?? 'Cloud'} is {selectedStatus?.connected ? 'connected' : 'not connected'}.</span>
          <button
            type="button"
            className="picker-btn picker-btn-secondary"
            disabled={!selectedProvider || busy === selectedProvider}
            onClick={connect}
          >
            {selectedStatus?.connected ? 'Reauthorize' : 'Authorize'}
          </button>
        </div>

        <label className="wizard-field">
          <span>Local parent folder</span>
          <div className="path-picker">
            <input value={parentPath} readOnly placeholder="Choose a folder" />
            <button type="button" className="picker-btn picker-btn-secondary" onClick={chooseParent}>
              Choose...
            </button>
          </div>
        </label>

        <div className="cloud-book-list">
          {!selectedStatus?.connected ? (
            <div className="picker-empty">Authorize the provider to list cloud notebooks.</div>
          ) : loadingBooks ? (
            <div className="picker-empty">Loading cloud notebooks...</div>
          ) : books.length === 0 ? (
            <div className="picker-empty">No Syllepsis notebooks found in this cloud account.</div>
          ) : (
            books.map((book) => (
              <button
                key={`${book.layout}:${book.remote_root}:${book.book_id}`}
                type="button"
                className="cloud-book-row"
                disabled={!parentPath || busy === book.book_id}
                onClick={() => openCloudBook(book)}
              >
                <span className="tracked-book-name">{book.name}</span>
                <span className="tracked-book-path">{new Date(book.updated_at).toLocaleString()}</span>
              </button>
            ))
          )}
        </div>

        {unreadableBooks.length > 0 && (
          <div className="picker-empty">
            {unreadableBooks.length} cloud notebook folder{unreadableBooks.length === 1 ? '' : 's'} could not be read:
            {unreadableBooks.map((entry) => (
              <div key={entry.remote_path} title={entry.error}>{entry.remote_path}</div>
            ))}
          </div>
        )}

        <div className="wizard-actions">
          <button type="button" className="picker-btn picker-btn-secondary" onClick={onCancel}>
            Cancel
          </button>
          <button type="button" className="picker-btn picker-btn-secondary" disabled={!selectedStatus?.connected} onClick={loadBooks}>
            Refresh
          </button>
        </div>
      </div>
    </WizardShell>
  );
}

function upsertCloudStatus(
  statuses: CloudSyncProviderStatus[],
  nextStatus: CloudSyncProviderStatus,
): CloudSyncProviderStatus[] {
  const replaced = statuses.map((status) =>
    status.provider === nextStatus.provider ? nextStatus : status
  );
  return replaced.some((status) => status.provider === nextStatus.provider)
    ? replaced
    : [...statuses, nextStatus];
}

function WizardShell({ title, onCancel, children }: { title: string; onCancel: () => void; children: ReactNode }) {
  return (
    <div className="wizard-backdrop" role="presentation">
      <section className="wizard-panel" role="dialog" aria-modal="true" aria-labelledby="wizard-title">
        <div className="wizard-header">
          <h2 id="wizard-title">{title}</h2>
          <button className="wizard-close" onClick={onCancel} aria-label="Close">
            x
          </button>
        </div>
        {children}
      </section>
    </div>
  );
}

// ──────────────────────────────────────────────
// Main workspace (book is open)
// ──────────────────────────────────────────────
function readDesktopSidebarShell(): boolean {
  return typeof window !== 'undefined' && window.matchMedia
    ? window.matchMedia('(min-width: 901px)').matches
    : true;
}

function NoteLoadIssuesBanner() {
  const [issues, setIssues] = useState<NoteLoadIssue[]>([]);
  const [dismissed, setDismissed] = useState(false);

  useEffect(() => {
    api.noteLoadIssues().then(setIssues).catch(console.error);
  }, []);

  if (dismissed || issues.length === 0) return null;

  return (
    <div className="note-load-issues-banner" role="alert">
      <div className="note-load-issues-banner-text">
        <strong>{issues.length}</strong> note file{issues.length === 1 ? '' : 's'} could not be
        read and {issues.length === 1 ? 'was' : 'were'} left untouched on disk:
        <ul>
          {issues.map((issue) => (
            <li key={issue.path}>
              {issue.path} — {issue.error}
            </li>
          ))}
        </ul>
      </div>
      <button type="button" onClick={() => setDismissed(true)}>Dismiss</button>
    </div>
  );
}

// Surfaces failures of fire-and-forget UI actions that have no view of their own to report in.
function DismissibleErrorBanner({ message, onDismiss }: { message: string; onDismiss: () => void }) {
  return (
    <div className="note-load-issues-banner" role="alert">
      <div className="note-load-issues-banner-text">{message}</div>
      <button type="button" onClick={onDismiss}>Dismiss</button>
    </div>
  );
}

function Workspace() {
  const { view, editingNoteId, editingMode, setCategories, setUnsortedCount, openEditor, setPluginRenderLanguages, setPluginsLoaded } = useStore();
  const mobileSidebarOpen = useStore((s) => s.sidebarOpen);
  const setMobileSidebarOpen = useStore((s) => s.setSidebarOpen);
  const desktopSidebarCollapsed = useStore((s) => s.desktopSidebarCollapsed);
  const setDesktopSidebarCollapsed = useStore((s) => s.setDesktopSidebarCollapsed);
  const [desktopSidebarShell, setDesktopSidebarShell] = useState(readDesktopSidebarShell);
  const desktopSidebarHidden = desktopSidebarShell && desktopSidebarCollapsed;
  const workspaceClassName = [
    'workspace',
    mobileSidebarOpen ? 'mobile-sidebar-open' : '',
    desktopSidebarHidden ? 'desktop-sidebar-collapsed' : '',
  ].filter(Boolean).join(' ');

  // PIN-lock session status: fetch once on open, then stay current via the shared listener
  // (unlocks/locks/idle-relock from any command land here). The status store outlives the
  // workspace, so clear the previous book's status first: `refresh` keeps the old value on error.
  // On close, cancel any pending unlock prompt so it cannot unlock the next book.
  const refreshPinLock = usePinLockStore((s) => s.refresh);
  useEffect(() => {
    usePinLockStore.setState({ status: null });
    startPinLockListener();
    refreshPinLock();
    return () => {
      if (usePinLockStore.getState().modalOpen) usePinLockStore.getState().resolveModal(false);
    };
  }, [refreshPinLock]);

  // Refresh sidebar data on view change (i.e. when returning from the editor). Entering the
  // editor itself can't have changed anything yet, so skip the redundant fetch on that
  // transition — it would otherwise refire on both the way in and the way out of every edit.
  useEffect(() => {
    if (view === 'editor') return;
    api.allCategories().then(setCategories).catch(console.error);
    api.unsortedNotes().then((ns) => setUnsortedCount(ns.length)).catch(console.error);
  }, [view, setCategories, setUnsortedCount]);

  useEffect(() => {
    if (!mobileSidebarOpen) return;
    const handleEscape = (event: KeyboardEvent) => {
      if (event.key === 'Escape') setMobileSidebarOpen(false);
    };
    window.addEventListener('keydown', handleEscape);
    return () => window.removeEventListener('keydown', handleEscape);
  }, [mobileSidebarOpen, setMobileSidebarOpen]);

  useEffect(() => {
    if (typeof window === 'undefined' || !window.matchMedia) return;
    const mediaQuery = window.matchMedia('(min-width: 901px)');
    const handleChange = () => setDesktopSidebarShell(mediaQuery.matches);
    handleChange();
    mediaQuery.addEventListener('change', handleChange);
    return () => mediaQuery.removeEventListener('change', handleChange);
  }, []);

  // Load the set of code languages that render plugins claim (once per workspace).
  // setPluginsLoaded(true) on both success and error so the editor never waits forever.
  useEffect(() => {
    api
      .listPlugins()
      .then((plugins) => {
        const languages = plugins
          .filter((p) => p.kind === 'code_block_renderer')
          .flatMap((p) => p.languages.map((l) => l.toLowerCase()));
        setPluginRenderLanguages([...new Set(languages)]);
      })
      .catch(console.error)
      .finally(() => setPluginsLoaded(true));
  }, [setPluginRenderLanguages, setPluginsLoaded]);

  const [workspaceActionError, setWorkspaceActionError] = useState<string | null>(null);

  const handleNewNote = useCallback(async (type: ObjectType = 'note', classification?: ClassificationKind) => {
    try {
      const note = await api.createNote(type, '', undefined, classification ? { classification } : undefined);
      openEditor(note.id, 'edit');
    } catch (error) {
      setWorkspaceActionError(`Could not create the note: ${String(error)}`);
    }
  }, [openEditor]);

  const handleImportImage = useCallback(async () => {
    try {
      const selected = await openDialog({
        multiple: false,
        title: 'Import Picture or Drawing',
        filters: [{ name: 'Images', extensions: ['png', 'jpg', 'jpeg', 'gif', 'webp', 'svg'] }],
      });
      if (!selected || typeof selected !== 'string') return;
      const note = await api.importImageObject(selected);
      openEditor(note.id, 'edit');
    } catch (error) {
      setWorkspaceActionError(`Could not import the image: ${String(error)}`);
    }
  }, [openEditor]);

  const handleNewDrawing = useCallback(async () => {
    try {
      const note = await api.createDrawing('Drawing');
      openEditor(note.id, 'edit');
    } catch (error) {
      setWorkspaceActionError(`Could not create the drawing: ${String(error)}`);
    }
  }, [openEditor]);

  return (
    <div className={workspaceClassName}>
      <UnlockPinModal />
      <Sidebar
        onNewNote={handleNewNote}
        onImportImage={handleImportImage}
        onNewDrawing={handleNewDrawing}
        isMobileOpen={mobileSidebarOpen}
        onClose={() => setMobileSidebarOpen(false)}
        isDesktopCollapsed={desktopSidebarHidden}
        onDesktopCollapse={() => setDesktopSidebarCollapsed(true)}
      />
      {desktopSidebarHidden && (
        <button
          className="desktop-sidebar-tab"
          type="button"
          onClick={() => setDesktopSidebarCollapsed(false)}
          aria-label="Show navigation"
          aria-expanded={!desktopSidebarCollapsed}
        >
          <Icon name="chevron_right" size={18} />
        </button>
      )}
      {/* The editor and the master–detail Style Cards view have no PageHeader, so they keep the
          floating toggle. Every other view renders an in-flow menu button via PageHeader. */}
      {(view === 'editor' || view === 'style_cards') && (
        <button
          className="mobile-sidebar-toggle"
          type="button"
          onClick={() => setMobileSidebarOpen(true)}
          aria-label="Open navigation"
          aria-expanded={mobileSidebarOpen}
        >
          <Icon name="menu" size={22} />
        </button>
      )}
      {mobileSidebarOpen && (
        <button
          className="mobile-sidebar-backdrop"
          type="button"
          aria-label="Close navigation"
          onClick={() => setMobileSidebarOpen(false)}
        />
      )}
      <main className="workspace-main">
        <NoteLoadIssuesBanner />
        <WorkspaceNoticeBanner />
        {workspaceActionError && (
          <DismissibleErrorBanner message={workspaceActionError} onDismiss={() => setWorkspaceActionError(null)} />
        )}
        {view === 'editor' && editingNoteId ? (
          <Editor noteId={editingNoteId} initialMode={editingMode} />
        ) : view === 'book' ? (
          <BookView />
        ) : view === 'category' ? (
          <CategoryView />
        ) : view === 'search' ? (
          <SearchView />
        ) : view === 'graph' ? (
          <GraphView />
        ) : view === 'worlds' ? (
          <WorldView />
        ) : view === 'privacy' ? (
          <PrivacyView />
        ) : view === 'trash' ? (
          <TrashView />
        ) : view === 'packs' ? (
          <PacksView />
        ) : view === 'text_import' ? (
          <TextImportView />
        ) : view === 'stats' ? (
          <StatsView />
        ) : view === 'style_cards' ? (
          <StyleCardsView />
        ) : view === 'settings' ? (
          <SettingsView />
        ) : view === 'diagnostics' ? (
          <Diagnostics />
        ) : (
          <UnsortedQueue />
        )}
      </main>
      <LlmJobTray />
      <UnsavedEditNotice />
    </div>
  );
}

// ──────────────────────────────────────────────
// Root
// ──────────────────────────────────────────────
export default function App() {
  const { book, theme, themePref, syncSystemTheme, themeId, customThemes } = useStore();
  const [updateError, setUpdateError] = useState<string | null>(null);

  // One-shot startup update check (desktop only; silently no-ops elsewhere). If an update is
  // available, offer it non-blockingly; installing downloads then relaunches into the new build.
  useEffect(() => {
    let cancelled = false;
    (async () => {
      const update = await checkForUpdateOnStartup();
      if (cancelled || !update) return;
      const accepted = await ask(
        `Syllepsis ${update.version} is available. Update now?`,
        { title: 'Update available', kind: 'info' },
      );
      if (accepted) await installUpdate(update);
    })().catch((error) => {
      // The user accepted (or was being asked about) an update; a silent failure would leave
      // them waiting for a relaunch that never comes.
      if (!cancelled) setUpdateError(`Update failed: ${String(error)}`);
    });
    return () => {
      cancelled = true;
    };
  }, []);

  // When following the system theme, re-resolve live as the OS color scheme changes.
  useEffect(() => {
    if (themePref !== 'system') return;
    const mq = window.matchMedia('(prefers-color-scheme: dark)');
    const handler = () => syncSystemTheme();
    mq.addEventListener('change', handler);
    return () => mq.removeEventListener('change', handler);
  }, [themePref, syncSystemTheme]);

  // Apply the active theme family's token map for the current mode as inline custom properties,
  // overriding the base light.css/dark.css. Built-in Nordic resolves to the same values it has in
  // CSS; other built-ins and imported custom themes override here.
  const themeVars = resolveThemeVars(themeId, theme, customThemes);
  const themeStyle = resolveThemeStyle(themeId, customThemes);

  return (
    <div
      data-theme={theme}
      data-graph-edge={themeStyle.graphEdge}
      data-graph-node={themeStyle.graphNode}
      data-divider={themeStyle.divider}
      data-grid={themeStyle.grid}
      style={{ height: '100%', ...themeVars } as CSSProperties}
    >
      {updateError && <DismissibleErrorBanner message={updateError} onDismiss={() => setUpdateError(null)} />}
      {/* Keyed by path so swapping books (import-as-book) remounts every per-book component:
          load-issues banner, Sidebar sync provider, LLM job tray, PIN status. */}
      {book ? <Workspace key={book.path} /> : <BookPicker />}
    </div>
  );
}
