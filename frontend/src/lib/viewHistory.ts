// Per-session view history for Android Back on plain views: each move from one view (or
// category) to another records where the writer was, and Back returns there with the list's
// remembered scroll and scope. The editor keeps its own reading trail (lib/readingTrail): opening
// a note and Back out of it are not recorded here. Recorded by watching the app store rather than
// inside setView, because callers set the category before the view (setActiveCategory, then
// setView('category')) and only a before/after comparison sees the category that was left.

import { create } from 'zustand';
import { useEffect } from 'react';
import { useStore, type View } from './store';
import { useHeldListViewStore, type HeldListView } from './heldListViewStore';
import type { ReadingTrail } from './readingTrail';

/** Views kept for Back. A long history is a maze; older stops are rarely wanted. */
export const VIEW_HISTORY_MAX_ENTRIES = 20;
/** Newest entries that keep their list's items and scroll. Older ones reopen fresh, which bounds
 * memory on a low-end phone (a held Notebox carries every listed note's preview). */
export const VIEW_HISTORY_HELD_LIST_MAX_ENTRIES = 3;

export interface ViewLocation {
  view: View;
  /** The category shown when `view` is 'category', else null. */
  activeCategory: string | null;
}

export interface ViewHistoryEntry extends ViewLocation {
  /** The list as it was left (items, scope, scroll), restored on Back; null reopens it fresh. */
  heldListView: HeldListView<unknown> | null;
}

interface ViewHistoryStore {
  entries: readonly ViewHistoryEntry[];
}

export const useViewHistoryStore = create<ViewHistoryStore>(() => ({ entries: [] }));

/** Set while Back restores an entry, so the store change it makes is not recorded as a move. */
let restoringFromHistory = false;

interface RecordedAppState {
  view: View;
  activeCategory: string | null;
  readingTrail: ReadingTrail;
}

function locationOf(state: RecordedAppState): ViewLocation | null {
  if (state.view === 'editor') {
    // Leaving a note for another view: Back returns to the list the note was opened from.
    const base = state.readingTrail.entries[0];
    return base?.kind === 'view' ? { view: base.view, activeCategory: state.activeCategory } : null;
  }
  return { view: state.view, activeCategory: state.activeCategory };
}

function sameLocation(left: ViewLocation, right: ViewLocation): boolean {
  return left.view === right.view && (left.view !== 'category' || left.activeCategory === right.activeCategory);
}

/** The location the writer just left, if `previous` → `next` moved between views; null for no
 * move, a move into the editor, or Back out of it to the list it was opened from. */
export function locationLeft(previous: RecordedAppState, next: RecordedAppState): ViewLocation | null {
  if (next.view === 'editor') return null;
  const left = locationOf(previous);
  const arrived = locationOf(next);
  if (!left || !arrived || sameLocation(left, arrived)) return null;
  // A category view with no category (it was just deleted) is not a place to come back to.
  if (left.view === 'category' && left.activeCategory === null) return null;
  return { view: left.view, activeCategory: left.view === 'category' ? left.activeCategory : null };
}

/** Appends `left`, drops the oldest past the cap, and lets only the newest few keep a held list. */
export function entriesAfterLeaving(
  entries: readonly ViewHistoryEntry[], left: ViewLocation,
): ViewHistoryEntry[] {
  const appended = [...entries, { ...left, heldListView: null }].slice(-VIEW_HISTORY_MAX_ENTRIES);
  const firstEntryKeepingHeldList = appended.length - VIEW_HISTORY_HELD_LIST_MAX_ENTRIES;
  return appended.map((entry, index) => (
    index < firstEntryKeepingHeldList && entry.heldListView ? { ...entry, heldListView: null } : entry
  ));
}

function heldListMatches(held: HeldListView<unknown>, entry: ViewLocation): boolean {
  return held.view === entry.view && (entry.view !== 'category' || held.key === entry.activeCategory);
}

/** Called as the workspace drops a held list on a move away from it: the newest entry keeps it
 * when it is that list, so Back to it shows the same items, scope and scroll. */
export function keepHeldListViewForHistory(held: HeldListView<unknown> | null): void {
  if (!held) return;
  useViewHistoryStore.setState(({ entries }) => {
    const newest = entries.at(-1);
    if (!newest || newest.heldListView || !heldListMatches(held, newest)) return {};
    return { entries: [...entries.slice(0, -1), { ...newest, heldListView: held }] };
  });
}

/** True when the category is gone: Back skips it rather than show an empty category view. */
function categoryNoLongerExists(entry: ViewLocation, categories: readonly { name: string }[]): boolean {
  if (entry.view !== 'category') return false;
  return !categories.some((category) => category.name === entry.activeCategory);
}

/** True when Back would land somewhere: some entry is not a since-deleted category. The history
 * Back layer is active only then, so with only dead entries left Back leaves the app at once. */
export function hasLiveViewHistoryEntry(
  entries: readonly ViewLocation[], categories: readonly { name: string }[],
): boolean {
  return entries.some((entry) => !categoryNoLongerExists(entry, categories));
}

/** Back on a plain view: returns to the newest recorded view. False when there is none. */
export function goBackView(): boolean {
  const remaining = [...useViewHistoryStore.getState().entries];
  const { categories } = useStore.getState();
  let entry = remaining.pop();
  while (entry && categoryNoLongerExists(entry, categories)) entry = remaining.pop();
  useViewHistoryStore.setState({ entries: remaining });
  if (!entry) return false;
  if (entry.heldListView) useHeldListViewStore.setState({ held: entry.heldListView });
  restoringFromHistory = true;
  try {
    useStore.setState({ view: entry.view, activeCategory: entry.activeCategory, sidebarOpen: false });
  } finally {
    restoringFromHistory = false;
  }
  return true;
}

export function clearViewHistory(): void {
  useViewHistoryStore.setState({ entries: [] });
}

/** Records moves for as long as the workspace (one open book) is mounted. */
export function useViewHistoryRecording(): void {
  useEffect(() => {
    clearViewHistory();
    const stopRecording = useStore.subscribe((next, previous) => {
      if (restoringFromHistory || next.book?.path !== previous.book?.path) return;
      const left = locationLeft(previous, next);
      if (left) useViewHistoryStore.setState(({ entries }) => ({ entries: entriesAfterLeaving(entries, left) }));
    });
    return () => {
      stopRecording();
      clearViewHistory();
    };
  }, []);
}
