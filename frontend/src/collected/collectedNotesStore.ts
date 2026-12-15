// Collected notes: a small, temporary working set for the open book, gathered from Search, Related
// notes and the Graph to compare and then draft from. It is a scratch list, not a collections
// feature: kept in memory only (so nothing about a note that is later locked stays on disk) and
// dropped when the book closes.
//
// An entry holds ids and, for a passage, the search hit's words for it. Those words are never shown
// as they are: everything on screen is rebuilt from the note as it is now (loadCollectedNotes).

import { create } from 'zustand';
import { ulidTail } from '../lib/noteLinks';
import { useStore } from '../lib/store';
import type { SearchHitPassage } from '../types';

export type CollectedOrigin = 'search' | 'related' | 'graph';

export const COLLECTED_ORIGIN_LABELS: Record<CollectedOrigin, string> = {
  search: 'From Search',
  related: 'From Related',
  graph: 'From Graph',
};

export interface CollectedEntry {
  /** `collectedEntryKey` of the note and passage: the same one is never listed twice. */
  key: string;
  noteId: string;
  origin: CollectedOrigin;
  /** The chosen passage; null for the whole note. */
  passage: SearchHitPassage | null;
  /** The search that found it ('' elsewhere): lands Find on the passage, marks a table's row. */
  searchQuery: string;
}

export type CollectRequest = Pick<CollectedEntry, 'noteId' | 'origin'>
  & Partial<Pick<CollectedEntry, 'passage' | 'searchQuery'>>;

/** Keyed on the ulid tail, which a rename keeps. Results fetched again bring new passage objects,
 * so a passage is known by its words. */
export function collectedEntryKey(noteId: string, passage: SearchHitPassage | null = null): string {
  const tail = ulidTail(noteId).toLowerCase();
  return passage ? JSON.stringify([tail, passage.heading_slug, passage.quote, passage.excerpt]) : tail;
}

interface CollectedNotesState {
  /** In the writer's order: collecting appends. */
  entries: readonly CollectedEntry[];
  /** The question typed in the panel; kept with the list, so closing the panel does not lose it. */
  question: string;
  panelOpen: boolean;
}

const NOTHING_COLLECTED: CollectedNotesState = { entries: [], question: '', panelOpen: false };

export const useCollectedNotesStore = create<CollectedNotesState>(() => NOTHING_COLLECTED);

const { getState, setState } = useCollectedNotesStore;

// Ids mean nothing in another book, so the list goes with the book it was made in.
useStore.subscribe((state, previous) => {
  if ((state.book?.path ?? null) !== (previous.book?.path ?? null)) setState(NOTHING_COLLECTED);
});

export function addCollectedEntry({ noteId, origin, passage = null, searchQuery = '' }: CollectRequest): CollectedEntry {
  const entry: CollectedEntry = { key: collectedEntryKey(noteId, passage), noteId, origin, passage, searchQuery };
  setState(({ entries }) => (
    entries.some((existing) => existing.key === entry.key) ? {} : { entries: [...entries, entry] }
  ));
  return entry;
}

export function removeCollectedEntries(keys: readonly string[]): void {
  setState(({ entries }) => ({ entries: entries.filter((entry) => !keys.includes(entry.key)) }));
}

/** Swaps two entries: the panel moves one past its neighbour on screen, which may skip over
 * entries that are left out and so not shown. */
export function swapCollectedEntries(firstKey: string, secondKey: string): void {
  setState(({ entries }) => {
    const first = entries.find((entry) => entry.key === firstKey);
    const second = entries.find((entry) => entry.key === secondKey);
    if (!first || !second) return {};
    return { entries: entries.map((entry) => (entry === first ? second : entry === second ? first : entry)) };
  });
}

/** Empties the list and question, and returns what puts them back (Undo), ahead of anything
 * collected since. Does nothing once another book is open. */
export function clearCollectedNotes(): () => void {
  const { entries, question } = getState();
  const bookPath = useStore.getState().book?.path ?? null;
  setState({ entries: [], question: '' });
  return () => {
    if ((useStore.getState().book?.path ?? null) !== bookPath) return;
    setState((current) => {
      const restoredKeys = new Set(entries.map((entry) => entry.key));
      return {
        entries: [...entries, ...current.entries.filter((entry) => !restoredKeys.has(entry.key))],
        question: current.question || question,
      };
    });
  };
}

export function setCollectedQuestion(question: string): void {
  setState({ question });
}

export function openCollectedNotesPanel(): void {
  setState({ panelOpen: true });
}

export function closeCollectedNotesPanel(): void {
  setState({ panelOpen: false });
}

export function useIsCollected(noteId: string, passage: SearchHitPassage | null = null): boolean {
  const key = collectedEntryKey(noteId, passage);
  return useCollectedNotesStore((state) => state.entries.some((entry) => entry.key === key));
}
