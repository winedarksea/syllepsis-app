// "Load from Cloud" wizard: authorize a provider, list its Syllepsis notebooks, and open one
// into a local folder.

import { useCallback, useEffect, useState } from 'react';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { listen } from '@tauri-apps/api/event';
import { api } from './lib/api';
import { startCloudProviderConnect } from './lib/cloudConnect';
import { BookParentFolderField } from './BookParentFolderField';
import { WizardShell, type BookWizardProps } from './bookWizards';
import type {
  CloudBookSummary, CloudSyncProviderDescriptor, CloudSyncProviderStatus, UnreadableCloudBookEntry,
} from './types';

export function CloudBookWizard({ onCancel, onCreated, onError }: BookWizardProps) {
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

  const applyCompletedConnect = useCallback((status: CloudSyncProviderStatus) => {
    setStatuses((current) => upsertCloudStatus(current, status));
    setSelectedProvider(status.provider);
    setBusy(null);
  }, []);

  useEffect(() => {
    let unlistenCompleted: (() => void) | undefined;
    let unlistenFailed: (() => void) | undefined;
    let disposed = false;

    Promise.all([
      listen<CloudSyncProviderStatus>('cloud-sync://oauth-completed', (event) => {
        applyCompletedConnect(event.payload);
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
  }, [applyCompletedConnect, onError]);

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
      await startCloudProviderConnect(selectedProvider, applyCompletedConnect);
    } catch (error) {
      setBusy(null);
      onError(String(error));
    }
  }, [applyCompletedConnect, onError, selectedProvider]);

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

        <BookParentFolderField
          parentPath={parentPath}
          setParentPath={setParentPath}
          onChooseParent={chooseParent}
          onError={onError}
        />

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
