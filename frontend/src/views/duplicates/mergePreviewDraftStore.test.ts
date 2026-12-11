// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { useStore } from '../../lib/store';
import type { BookInfo, MergeDraft, MergeNotesRequest } from '../../types';
import {
  flushPendingMergePreviewDraftWrites, pendingMergePreviewFor, useMergePreviewDraftStore, type PendingMergePreview,
} from './mergePreviewDraftStore';

const REQUEST: MergeNotesRequest = { target_note_id: 'target', source_note_ids: ['source'] };
const DRAFT: MergeDraft = {
  target_note_id: 'target', source_note_ids: ['source'], title: 'T', summary: '', body: 'proposed',
  categories: [], successor_repoints: [], base_content_hashes: { target: 'h1', source: 'h2' },
  privacy: { flags: { hidden: false, exclude_from_search: false, exclude_from_publish: false }, lock: 'none', warnings: [] },
};
const persistenceOptions = useMergePreviewDraftStore.persist.getOptions();
if (persistenceOptions.name === undefined) {
  throw new Error('Expected a persistence key for merge preview drafts');
}
const STORAGE_KEY = persistenceOptions.name;

function pendingPreview(overrides: Partial<PendingMergePreview> = {}): PendingMergePreview {
  return {
    request: REQUEST,
    draft: DRAFT,
    edited: { title: 'T', summary: '', body: 'my unfinished edit' },
    conflictNotice: null,
    unconfirmedConflictFields: [],
    ...overrides,
  };
}

/** The test runner's localStorage is not usable, so the store sees an in-memory Storage. */
function installInMemoryLocalStorage() {
  const values = new Map<string, string>();
  vi.stubGlobal('localStorage', {
    getItem: (key: string) => values.get(key) ?? null,
    setItem: (key: string, value: string) => { values.set(key, value); },
    removeItem: (key: string) => { values.delete(key); },
    clear: () => values.clear(),
  });
}

function openBook(path: string) {
  useStore.setState({ book: { path } as BookInfo });
}

/** The on-disk state as the store last wrote it, parsed. */
function storedDrafts(): Record<string, Record<string, unknown>> {
  flushPendingMergePreviewDraftWrites();
  const raw = localStorage.getItem(STORAGE_KEY);
  return raw ? JSON.parse(raw).state.pendingByBookKey : {};
}

/** Simulates a reload: memory is emptied, the disk keeps what the store last wrote, then the
 * store reads the disk again. */
async function reloadFromDisk() {
  flushPendingMergePreviewDraftWrites();
  const diskSnapshot = localStorage.getItem(STORAGE_KEY);
  useMergePreviewDraftStore.setState({ pendingByBookKey: {}, pendingByTargetId: {} });
  flushPendingMergePreviewDraftWrites();
  if (diskSnapshot === null) localStorage.removeItem(STORAGE_KEY);
  else localStorage.setItem(STORAGE_KEY, diskSnapshot);
  await useMergePreviewDraftStore.persist.rehydrate();
}

beforeEach(() => {
  flushPendingMergePreviewDraftWrites();
  installInMemoryLocalStorage();
  useStore.setState({ book: null });
  useMergePreviewDraftStore.setState({ activeBookKey: '', pendingByBookKey: {}, pendingByTargetId: {} });
});

describe('mergePreviewDraftStore persistence', () => {
  it('a draft with edits survives a reload and is restored for the same merge', async () => {
    openBook('/books/field-notes');
    useMergePreviewDraftStore.getState().savePendingMergePreview(pendingPreview());

    await reloadFromDisk();

    expect(pendingMergePreviewFor(REQUEST, [])).toMatchObject(pendingPreview());
  });

  it('never restores a stored draft whose sources no longer match the merge', async () => {
    openBook('/books/field-notes');
    useMergePreviewDraftStore.getState().savePendingMergePreview(pendingPreview());
    await reloadFromDisk();

    const differentSources: MergeNotesRequest = { target_note_id: 'target', source_note_ids: ['other'] };

    expect(pendingMergePreviewFor(differentSources, [])).toBeNull();
  });

  it('drops every saved draft involving a note once that note is PIN-locked', () => {
    openBook('/books/field-notes');
    useMergePreviewDraftStore.getState().savePendingMergePreview(pendingPreview());

    useMergePreviewDraftStore.getState().clearPendingMergePreviewsInvolvingNotes(['source']);

    expect(useMergePreviewDraftStore.getState().pendingByTargetId).toEqual({});
    expect(storedDrafts()).toEqual({});
  });

  it('never persists a preview that involves a PIN-locked note', () => {
    openBook('/books/field-notes');
    useMergePreviewDraftStore.getState().savePendingMergePreview(pendingPreview({ pinLockedNoteIds: ['source'] }));

    expect(useMergePreviewDraftStore.getState().pendingByTargetId).toEqual({});
    expect(storedDrafts()).toEqual({});
  });

  it('a locked save also drops the unlocked draft it replaces for the same target', () => {
    openBook('/books/field-notes');
    const store = useMergePreviewDraftStore.getState();
    store.savePendingMergePreview(pendingPreview());
    store.savePendingMergePreview(pendingPreview({ pinLockedNoteIds: ['target'] }));

    expect(storedDrafts()).toEqual({});
  });

  it('drops a PIN-locked entry found on disk at load', async () => {
    openBook('/books/field-notes');
    localStorage.setItem(STORAGE_KEY, JSON.stringify({
      state: { pendingByBookKey: { '/books/field-notes': { target: pendingPreview({ pinLockedNoteIds: ['source'] }) } } },
      version: 1,
    }));

    await useMergePreviewDraftStore.persist.rehydrate();

    expect(pendingMergePreviewFor(REQUEST, [])).toBeNull();
  });

  it('shows only the open book\'s drafts, and restores another book\'s drafts when it is reopened', async () => {
    openBook('/books/field-notes');
    useMergePreviewDraftStore.getState().savePendingMergePreview(pendingPreview({ edited: { title: 'T', summary: '', body: 'book A edit' } }));

    openBook('/books/other');
    expect(pendingMergePreviewFor(REQUEST, [])).toBeNull();
    useMergePreviewDraftStore.getState().savePendingMergePreview(pendingPreview({ edited: { title: 'T', summary: '', body: 'book B edit' } }));

    openBook('/books/field-notes');
    expect(pendingMergePreviewFor(REQUEST, [])?.edited.body).toBe('book A edit');
    expect(Object.keys(storedDrafts()).sort()).toEqual(['/books/field-notes', '/books/other']);
  });

  it('forgets a book\'s drafts from the disk once they are cleared', () => {
    openBook('/books/field-notes');
    const store = useMergePreviewDraftStore.getState();
    store.savePendingMergePreview(pendingPreview());
    store.clearPendingMergePreview('target');

    expect(storedDrafts()).toEqual({});
  });

  it('refuses to restore a draft whose note was PIN-locked elsewhere since it was saved', async () => {
    openBook('/books/field-notes');
    useMergePreviewDraftStore.getState().savePendingMergePreview(pendingPreview());
    await reloadFromDisk();

    expect(pendingMergePreviewFor(REQUEST, ['source'])).toBeNull();
  });

  it('drops a draft older than the maximum age at load', async () => {
    openBook('/books/field-notes');
    const longAgoMs = Date.now() - 30 * 24 * 60 * 60 * 1000;
    localStorage.setItem(STORAGE_KEY, JSON.stringify({
      state: { pendingByBookKey: { '/books/field-notes': { target: pendingPreview({ savedAtMs: longAgoMs }) } } },
      version: 1,
    }));

    await useMergePreviewDraftStore.persist.rehydrate();

    expect(pendingMergePreviewFor(REQUEST, [])).toBeNull();
  });

  it('coalesces keystroke saves into one localStorage write', () => {
    openBook('/books/field-notes');
    const store = useMergePreviewDraftStore.getState();
    store.savePendingMergePreview(pendingPreview({ edited: { title: 'T', summary: '', body: 'a' } }));
    store.savePendingMergePreview(pendingPreview({ edited: { title: 'T', summary: '', body: 'ab' } }));

    expect(localStorage.getItem(STORAGE_KEY)).toBeNull();
    expect((storedDrafts()['/books/field-notes'].target as PendingMergePreview).edited.body).toBe('ab');
  });
});
