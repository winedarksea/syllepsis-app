import { beforeEach, describe, expect, it } from 'vitest';
import type { MassDeletionRefusal } from '../types';
import { useStore } from './store';
import {
  cloudSyncFinishedIsForOpenBook,
  describeSyncPassFailure,
  routeCloudSyncFinished,
  routeSyncPassRejection,
  syncPassFailureOf,
  useMassDeletionRefusalStore,
} from './massDeletionRefusalStore';

const OPEN_BOOK_PATH = '/books/field-notes';
const OTHER_BOOK_PATH = '/books/other';
const OPEN_BOOK_ID = 'book-1';

function refusalWith(overrides: Partial<MassDeletionRefusal> = {}): MassDeletionRefusal {
  return {
    book_id: 'book-1',
    provider: 'dropbox',
    resolved_remote_root: '/Syllepsis/Field Notes',
    refused_directions: [{ direction: 'remote', reason: 'opposite_side_empty' }],
    local_deletion_paths: [],
    remote_deletion_paths: ['a.md', 'b.md', 'c.md'],
    local_deletion_count: 0,
    remote_deletion_count: 3,
    local_syncable_file_count: 0,
    remote_syncable_file_count: 3,
    refusal_fingerprint: 'fp-1',
    ...overrides,
  };
}

describe('mass-deletion refusal store', () => {
  beforeEach(() => {
    useStore.setState({ book: { name: 'Field Notes', path: OPEN_BOOK_PATH, book_id: OPEN_BOOK_ID, open_warning: null } });
    useMassDeletionRefusalStore.setState({ pending: null });
  });

  it('stores a refusal raised in the open book with its retry target', () => {
    const stored = useMassDeletionRefusalStore.getState().openRefusal(
      refusalWith(), { kind: 'folder', remotePath: '/remote/notes' }, OPEN_BOOK_PATH,
    );
    expect(stored).toBe(true);
    expect(useMassDeletionRefusalStore.getState().pending?.target).toEqual({ kind: 'folder', remotePath: '/remote/notes' });
  });

  it('drops a refusal whose book is no longer open', () => {
    const stored = useMassDeletionRefusalStore.getState().openRefusal(
      refusalWith(), { kind: 'cloud', provider: 'dropbox' }, OTHER_BOOK_PATH,
    );
    expect(stored).toBe(false);
    expect(useMassDeletionRefusalStore.getState().pending).toBeNull();
  });

  it('routes a refused cloud rejection to a cloud target and reports it as handled', () => {
    const handled = routeSyncPassRejection(
      { kind: 'mass_deletion_refused', detail: refusalWith() }, { kind: 'cloud', provider: 'dropbox' }, OPEN_BOOK_PATH,
    );
    expect(handled).toBe(true);
    expect(useMassDeletionRefusalStore.getState().pending?.target).toEqual({ kind: 'cloud', provider: 'dropbox' });
  });

  it('leaves plain rejections to the caller and stores nothing', () => {
    const handled = routeSyncPassRejection(
      { kind: 'message', detail: 'Offline' }, { kind: 'cloud', provider: 'dropbox' }, OPEN_BOOK_PATH,
    );
    expect(handled).toBe(false);
    expect(useMassDeletionRefusalStore.getState().pending).toBeNull();
  });

  it('reports a refusal as handled even when its book has closed, so no error is shown for it', () => {
    const handled = routeSyncPassRejection(
      { kind: 'mass_deletion_refused', detail: refusalWith() }, { kind: 'cloud', provider: 'dropbox' }, OTHER_BOOK_PATH,
    );
    expect(handled).toBe(true);
    expect(useMassDeletionRefusalStore.getState().pending).toBeNull();
  });

  it('lets a finished cloud pass without a refusal supersede the pending refusal for that provider only', () => {
    routeCloudSyncFinished({ provider: 'dropbox', book_id: OPEN_BOOK_ID, mass_deletion_refusal: refusalWith() }, OPEN_BOOK_PATH);
    routeCloudSyncFinished({ provider: 'gdrive', book_id: OPEN_BOOK_ID, report: undefined }, OPEN_BOOK_PATH);
    expect(useMassDeletionRefusalStore.getState().pending).not.toBeNull();

    routeCloudSyncFinished({ provider: 'dropbox', book_id: OPEN_BOOK_ID, error: 'Network down' }, OPEN_BOOK_PATH);
    expect(useMassDeletionRefusalStore.getState().pending).toBeNull();
  });

  it('replaces the pending refusal when a changed deletion set arrives', () => {
    routeCloudSyncFinished({ provider: 'dropbox', book_id: OPEN_BOOK_ID, mass_deletion_refusal: refusalWith() }, OPEN_BOOK_PATH);
    routeCloudSyncFinished(
      { provider: 'dropbox', book_id: OPEN_BOOK_ID, mass_deletion_refusal: refusalWith({ remote_deletion_count: 5, refusal_fingerprint: 'fp-2' }) },
      OPEN_BOOK_PATH,
    );
    expect(useMassDeletionRefusalStore.getState().pending?.refusal.refusal_fingerprint).toBe('fp-2');
  });

  it('ignores a finished cloud pass for another notebook or for none', () => {
    routeCloudSyncFinished({ provider: 'dropbox', book_id: 'closed-book', mass_deletion_refusal: refusalWith() }, OPEN_BOOK_PATH);
    routeCloudSyncFinished({ provider: 'dropbox', book_id: null, mass_deletion_refusal: refusalWith() }, OPEN_BOOK_PATH);
    expect(useMassDeletionRefusalStore.getState().pending).toBeNull();

    routeCloudSyncFinished({ provider: 'dropbox', book_id: OPEN_BOOK_ID, mass_deletion_refusal: refusalWith() }, OPEN_BOOK_PATH);
    routeCloudSyncFinished({ provider: 'dropbox', book_id: 'closed-book', error: 'Network down' }, OPEN_BOOK_PATH);
    expect(useMassDeletionRefusalStore.getState().pending).not.toBeNull();
    expect(cloudSyncFinishedIsForOpenBook({ provider: 'dropbox', book_id: OPEN_BOOK_ID })).toBe(true);
    expect(cloudSyncFinishedIsForOpenBook({ provider: 'dropbox', book_id: 'closed-book' })).toBe(false);
  });

  it('keeps a newer refusal when discardIfCurrent runs for the one it replaced', () => {
    const store = useMassDeletionRefusalStore;
    store.getState().openRefusal(refusalWith(), { kind: 'cloud', provider: 'dropbox' }, OPEN_BOOK_PATH);
    const older = store.getState().pending!;
    store.getState().openRefusal(refusalWith({ refusal_fingerprint: 'fp-2' }), { kind: 'cloud', provider: 'dropbox' }, OPEN_BOOK_PATH);
    store.getState().discardIfCurrent(older);
    expect(store.getState().pending?.refusal.refusal_fingerprint).toBe('fp-2');
  });

  it('discards the stored refusal when the same refusal arrives as a different object', () => {
    const store = useMassDeletionRefusalStore;
    store.getState().openRefusal(refusalWith(), { kind: 'cloud', provider: 'dropbox' }, OPEN_BOOK_PATH);
    const shownInDialog = store.getState().pending!;
    // Re-delivered (or reopened from Settings): equal by value, not the same object.
    store.getState().openRefusal(refusalWith(), { kind: 'cloud', provider: 'dropbox' }, OPEN_BOOK_PATH);
    expect(store.getState().pending).not.toBe(shownInDialog);
    store.getState().discardIfCurrent(shownInDialog);
    expect(store.getState().pending).toBeNull();
  });

  it('keeps a refusal with the same fingerprint for another provider or book', () => {
    const store = useMassDeletionRefusalStore;
    store.getState().openRefusal(refusalWith({ provider: 'onedrive' }), { kind: 'cloud', provider: 'onedrive' }, OPEN_BOOK_PATH);
    store.getState().discardIfCurrent({ refusal: refusalWith(), target: { kind: 'cloud', provider: 'dropbox' }, bookPath: OPEN_BOOK_PATH });
    expect(store.getState().pending?.refusal.provider).toBe('onedrive');
    store.getState().discardIfCurrent({
      refusal: refusalWith({ provider: 'onedrive', book_id: 'book-2' }),
      target: { kind: 'cloud', provider: 'onedrive' },
      bookPath: OPEN_BOOK_PATH,
    });
    expect(store.getState().pending?.refusal.provider).toBe('onedrive');
  });
});

describe('sync pass failure parsing', () => {
  it('recognises only the two structured failure kinds', () => {
    expect(syncPassFailureOf({ kind: 'message', detail: 'x' })).toEqual({ kind: 'message', detail: 'x' });
    expect(syncPassFailureOf({ kind: 'other', detail: 'x' })).toBeNull();
    expect(syncPassFailureOf('plain string')).toBeNull();
    expect(syncPassFailureOf(null)).toBeNull();
  });

  it('describes a message failure by its detail and a plain error by its text', () => {
    expect(describeSyncPassFailure({ kind: 'message', detail: 'Offline' })).toBe('Offline');
    expect(describeSyncPassFailure('Something failed')).toBe('Something failed');
  });
});
