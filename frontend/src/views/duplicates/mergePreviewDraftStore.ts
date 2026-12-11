// Unfinished merge previews, keyed by target note id, so the user's edited merge text outlives
// the preview dialog. The dialog lives inside the noteId-keyed editor; anything that navigates
// away (a link, a shortcut, a sync reload) unmounts it, and reopening the target restores the
// preview from here. Only previews with edits are kept: an untouched draft is cheap to re-prepare.
//
// Persisted to localStorage so a reload keeps them too. Drafts are grouped by book path because a
// draft is a proposal against one book's notes: `pendingByTargetId` only ever shows the open
// book's drafts. A restored draft is not re-prepared; committing re-checks content hashes and a
// conflict re-prepares around the user's edits (see mergeDraftReconcile.ts).
//
// PIN-locked notes are never kept, in memory or on disk: their text is decrypted only for the PIN
// session. Core refuses merges that involve a PIN-locked note today, so this guard covers a note
// locked while its preview is open, or locked elsewhere (sync, pack import) before it reopens:
// the dialog refuses to restore and clears such drafts. Drafts also expire after
// MERGE_PREVIEW_DRAFT_MAX_AGE_MS, so text of a note purged by a path that never reaches the
// dialog (scheduled sweep, removed book) does not stay in localStorage indefinitely.

import { create } from 'zustand';
import { createJSONStorage, persist, type StateStorage } from 'zustand/middleware';
import { useStore } from '../../lib/store';
import type { MergeDraft, MergeNotesRequest } from '../../types';
import type { MergeConflictNotice, MergeEditableFields } from './mergeDraftReconcile';

export interface PendingMergePreview {
  request: MergeNotesRequest;
  draft: MergeDraft;
  edited: MergeEditableFields;
  conflictNotice: MergeConflictNotice | null;
  /** Conflict fields still awaiting an explicit "keep mine". */
  unconfirmedConflictFields: (keyof MergeEditableFields)[];
  /** Target and sources that are PIN-locked, per the caller's note list. Omitted when the caller
   * has no lock info; such an entry is treated as unlocked. */
  pinLockedNoteIds?: string[];
  /** When the draft was last saved (ms since epoch); drafts past the max age are not restored. */
  savedAtMs?: number;
}

type PendingByTargetId = Record<string, PendingMergePreview>;
type PendingByBookKey = Record<string, PendingByTargetId>;

interface MergePreviewDraftState {
  /** Key of the open book (`NO_BOOK_KEY` when none). */
  activeBookKey: string;
  /** Every book's unfinished previews. Persisted. */
  pendingByBookKey: PendingByBookKey;
  /** `pendingByBookKey[activeBookKey]`: the open book's previews, read directly by the merge flow. */
  pendingByTargetId: PendingByTargetId;
  savePendingMergePreview: (pending: PendingMergePreview) => void;
  clearPendingMergePreview: (targetNoteId: string) => void;
  /** Drop every book's previews whose target or sources include any of `noteIds` (PIN-locked or purged). */
  clearPendingMergePreviewsInvolvingNotes: (noteIds: readonly string[]) => void;
}

const MERGE_PREVIEW_DRAFTS_STORAGE_KEY = 'syllepsis.mergePreviewDrafts';
const MERGE_PREVIEW_DRAFTS_STORAGE_VERSION = 1;
const NO_BOOK_KEY = '';
const MERGE_PREVIEW_DRAFT_MAX_AGE_MS = 14 * 24 * 60 * 60 * 1000;
// Typing in the preview saves on every keystroke; the localStorage write (all books' drafts,
// full bodies) is coalesced so low-end devices do not stringify and write per character.
// Pending writes are flushed when the page is hidden or unloaded.
const MERGE_PREVIEW_DRAFT_WRITE_DEBOUNCE_MS = 500;

function bookKeyOf(book: { path: string } | null): string {
  return book?.path ?? NO_BOOK_KEY;
}

/** Without localStorage (no webview storage, or a blocked origin) the drafts stay in memory only. */
function localStorageOrNull(): Storage | null {
  try {
    return globalThis.localStorage ?? null;
  } catch {
    return null;
  }
}

const pendingDraftWrites = new Map<string, string>();
let pendingDraftWriteTimer: ReturnType<typeof setTimeout> | null = null;

/** Write every coalesced draft value now. Exported for tests. */
export function flushPendingMergePreviewDraftWrites(): void {
  if (pendingDraftWriteTimer !== null) {
    clearTimeout(pendingDraftWriteTimer);
    pendingDraftWriteTimer = null;
  }
  for (const [name, value] of pendingDraftWrites) {
    // persist writes inside set(): a full quota must not throw out of the dialog's save effect.
    // The draft then stays in memory only.
    try {
      localStorageOrNull()?.setItem(name, value);
    } catch {
      // Ignored on purpose; see above.
    }
  }
  pendingDraftWrites.clear();
}

if (typeof window !== 'undefined' && typeof document !== 'undefined') {
  window.addEventListener('pagehide', flushPendingMergePreviewDraftWrites);
  document.addEventListener('visibilitychange', () => {
    if (typeof document !== 'undefined' && document.visibilityState === 'hidden') flushPendingMergePreviewDraftWrites();
  });
}

const draftStorage: StateStorage = {
  getItem: (name) => pendingDraftWrites.get(name) ?? localStorageOrNull()?.getItem(name) ?? null,
  setItem: (name, value) => {
    pendingDraftWrites.set(name, value);
    if (pendingDraftWriteTimer === null) {
      pendingDraftWriteTimer = setTimeout(flushPendingMergePreviewDraftWrites, MERGE_PREVIEW_DRAFT_WRITE_DEBOUNCE_MS);
    }
  },
  removeItem: (name) => {
    pendingDraftWrites.delete(name);
    localStorageOrNull()?.removeItem(name);
  },
};

function isPlainRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function isPinLockedPreview(pending: PendingMergePreview): boolean {
  return (pending.pinLockedNoteIds?.length ?? 0) > 0;
}

function isExpiredPreview(pending: PendingMergePreview, nowMs: number): boolean {
  return pending.savedAtMs === undefined || nowMs - pending.savedAtMs > MERGE_PREVIEW_DRAFT_MAX_AGE_MS;
}

function involvesAnyNote(pending: PendingMergePreview, noteIds: readonly string[]): boolean {
  return noteIds.includes(pending.request.target_note_id)
    || pending.request.source_note_ids.some((sourceNoteId) => noteIds.includes(sourceNoteId));
}

function withoutPinLockedEntries(entries: PendingByTargetId): PendingByTargetId {
  return Object.fromEntries(Object.entries(entries).filter(([, pending]) => !isPinLockedPreview(pending)));
}

function withoutTarget(entries: PendingByTargetId, targetNoteId: string): PendingByTargetId {
  const { [targetNoteId]: _removed, ...rest } = entries;
  return rest;
}

/** Entries for the open book, mirrored into `pendingByBookKey`. Empty books are dropped so
 * localStorage does not accumulate keys for books whose drafts were all committed. */
function stateWithActiveBookEntries(
  state: MergePreviewDraftState,
  entries: PendingByTargetId,
): Pick<MergePreviewDraftState, 'pendingByBookKey' | 'pendingByTargetId'> {
  const pendingByBookKey = { ...state.pendingByBookKey };
  if (Object.keys(entries).length > 0) pendingByBookKey[state.activeBookKey] = entries;
  else delete pendingByBookKey[state.activeBookKey];
  return { pendingByBookKey, pendingByTargetId: entries };
}

/** A stored value is untrusted (older builds, hand edits): anything that would not type-check as
 * a preview for its target is dropped rather than restored into the dialog. */
function isStoredPendingPreview(candidate: unknown, targetNoteId: string): candidate is PendingMergePreview {
  if (!isPlainRecord(candidate)) return false;
  const { request, draft, edited, unconfirmedConflictFields } = candidate;
  if (!isPlainRecord(request) || request.target_note_id !== targetNoteId) return false;
  if (!Array.isArray(request.source_note_ids)) return false;
  if (!isPlainRecord(draft) || !isPlainRecord(edited)) return false;
  return typeof edited.title === 'string' && typeof edited.summary === 'string' && typeof edited.body === 'string'
    && Array.isArray(unconfirmedConflictFields);
}

function sanitizeStoredPendingByBookKey(stored: unknown, nowMs: number): PendingByBookKey {
  if (!isPlainRecord(stored)) return {};
  const sanitized: PendingByBookKey = {};
  for (const [bookKey, storedEntries] of Object.entries(stored)) {
    if (!isPlainRecord(storedEntries)) continue;
    const validEntries: PendingByTargetId = {};
    for (const [targetNoteId, storedPending] of Object.entries(storedEntries)) {
      if (!isStoredPendingPreview(storedPending, targetNoteId)) continue;
      if (isPinLockedPreview(storedPending) || isExpiredPreview(storedPending, nowMs)) continue;
      validEntries[targetNoteId] = storedPending;
    }
    if (Object.keys(validEntries).length > 0) sanitized[bookKey] = validEntries;
  }
  return sanitized;
}

export const useMergePreviewDraftStore = create<MergePreviewDraftState>()(
  persist(
    (set) => ({
      activeBookKey: bookKeyOf(useStore.getState().book),
      pendingByBookKey: {},
      pendingByTargetId: {},
      savePendingMergePreview: (pending) => set((state) => {
        const targetNoteId = pending.request.target_note_id;
        // A locked preview replaces nothing: an earlier unlocked draft for the target is dropped too.
        const entries = isPinLockedPreview(pending)
          ? withoutTarget(state.pendingByTargetId, targetNoteId)
          : { ...state.pendingByTargetId, [targetNoteId]: { ...pending, savedAtMs: Date.now() } };
        return stateWithActiveBookEntries(state, entries);
      }),
      clearPendingMergePreview: (targetNoteId) => set((state) => {
        if (!(targetNoteId in state.pendingByTargetId)) return state;
        return stateWithActiveBookEntries(state, withoutTarget(state.pendingByTargetId, targetNoteId));
      }),
      clearPendingMergePreviewsInvolvingNotes: (noteIds) => set((state) => {
        if (noteIds.length === 0) return state;
        const pendingByBookKey: PendingByBookKey = {};
        for (const [bookKey, entries] of Object.entries(state.pendingByBookKey)) {
          const kept = Object.fromEntries(Object.entries(entries).filter(([, pending]) => !involvesAnyNote(pending, noteIds)));
          if (Object.keys(kept).length > 0) pendingByBookKey[bookKey] = kept;
        }
        return { pendingByBookKey, pendingByTargetId: pendingByBookKey[state.activeBookKey] ?? {} };
      }),
    }),
    {
      name: MERGE_PREVIEW_DRAFTS_STORAGE_KEY,
      version: MERGE_PREVIEW_DRAFTS_STORAGE_VERSION,
      storage: createJSONStorage(() => draftStorage),
      partialize: (state) => ({
        pendingByBookKey: Object.fromEntries(
          Object.entries(state.pendingByBookKey).map(([bookKey, entries]) => [bookKey, withoutPinLockedEntries(entries)]),
        ),
      }),
      merge: (persistedState, currentState) => {
        const stored = isPlainRecord(persistedState) ? persistedState.pendingByBookKey : undefined;
        const pendingByBookKey = sanitizeStoredPendingByBookKey(stored, Date.now());
        return {
          ...currentState,
          pendingByBookKey,
          pendingByTargetId: pendingByBookKey[currentState.activeBookKey] ?? {},
        };
      },
    },
  ),
);

// Switching books swaps in that book's drafts, so the shown set never mixes books.
useStore.subscribe((state) => {
  const nextBookKey = bookKeyOf(state.book);
  if (nextBookKey === useMergePreviewDraftStore.getState().activeBookKey) return;
  useMergePreviewDraftStore.setState((current) => ({
    activeBookKey: nextBookKey,
    pendingByTargetId: current.pendingByBookKey[nextBookKey] ?? {},
  }));
});

/** The pending preview for `request`, if one exists for the same target and sources, is not
 * expired, and involves none of `currentlyPinLockedNoteIds` (locks can arrive by sync or pack
 * import after the draft was saved). A refused preview is ignored, not cleared: this runs during
 * render (a useState initializer), where updating the store would re-render other subscribers
 * mid-render. The dialog clears locked drafts in an effect; its next save replaces stale ones. */
export function pendingMergePreviewFor(
  request: MergeNotesRequest,
  currentlyPinLockedNoteIds: readonly string[],
): PendingMergePreview | null {
  const pending = useMergePreviewDraftStore.getState().pendingByTargetId[request.target_note_id];
  if (!pending) return null;
  if (isExpiredPreview(pending, Date.now()) || involvesAnyNote(pending, currentlyPinLockedNoteIds)) return null;
  const sameSources = pending.request.source_note_ids.join('\n') === request.source_note_ids.join('\n');
  return sameSources ? pending : null;
}
