// The last list view's items and scroll position, held while the editor is open so Back shows
// them at once. Before, Back remounted the list, which refetched every note (seconds on a low-end
// phone with a big book) and lost the scroll position. Only one view is held, and the workspace
// drops it on any move to a view other than the editor or the held one.

import { create } from 'zustand';
import { bookChangedSince, type BookChangeMarks } from './bookChangeMarks';
import { noteChecklistSummary } from './checklistProgress';
import type { NoteDto } from '../types';

export type HeldListViewName = 'unsorted' | 'category' | 'book' | 'search';

export interface HeldListView<State> {
  view: HeldListViewName;
  /** Which instance of the view (the category shown); a different key is not served. */
  key: string;
  bookPath: string;
  state: State;
  scrollTop: number;
  marks: BookChangeMarks;
  /** Notes the editor saved while this was held, newest last, for patching the items. */
  savedNotes: NoteDto[];
}

interface HeldListViewStore {
  held: HeldListView<unknown> | null;
}

export const useHeldListViewStore = create<HeldListViewStore>(() => ({ held: null }));

/** Called by a list view as it unmounts. `freshAsOf` is the marks when `state` was last read from
 * the backend: a view that unmounts before a pending revalidation ran must stay marked changed. */
export function holdListView<State>(
  view: HeldListViewName, key: string, bookPath: string, state: State, scrollTop: number,
  freshAsOf: BookChangeMarks,
) {
  useHeldListViewStore.setState({
    held: { view, key, bookPath, state, scrollTop, marks: freshAsOf, savedNotes: [] },
  });
}

export interface HeldListViewOnReturn<State> {
  state: State;
  scrollTop: number;
  /** Something may have changed since it was held: show it, then revalidate. */
  changed: boolean;
  /** The marks `state` is current as of. */
  marks: BookChangeMarks;
  savedNotes: NoteDto[];
}

/** The held view for `view`/`key`/`bookPath`, or null. Not consumed: StrictMode reads twice. */
export function peekHeldListView<State>(
  view: HeldListViewName, key: string, bookPath: string | null,
): HeldListViewOnReturn<State> | null {
  const held = useHeldListViewStore.getState().held;
  if (!held || held.view !== view || held.key !== key || held.bookPath !== bookPath) return null;
  return {
    state: held.state as State,
    scrollTop: held.scrollTop,
    changed: bookChangedSince(held.marks),
    marks: held.marks,
    savedNotes: held.savedNotes,
  };
}

/** The editor reports each saved note so a held list can show the new title and text at once. */
export function recordNoteSavedWhileListHeld(note: NoteDto) {
  useHeldListViewStore.setState((store) => (
    store.held ? { held: { ...store.held, savedNotes: [...store.held.savedNotes, note] } } : {}
  ));
}

export function dropHeldListView() {
  useHeldListViewStore.setState({ held: null });
}

/** A full note as a list holds it: body cut to a preview the same way list previews are, so a
 * held item can never be mistaken for a full note. The checklist is counted before the cut, as core
 * does: the cut body cannot establish progress. */
export function noteAsListPreview(note: NoteDto, previewChars: number): NoteDto {
  return {
    ...note,
    checklist: noteChecklistSummary(note),
    body: Array.from(note.body).slice(0, previewChars).join(''),
    body_is_preview: true,
  };
}

/** `items` with each note the editor saved replaced by its saved copy. */
export function patchSavedNotesIntoList(items: NoteDto[], savedNotes: NoteDto[], previewChars: number): NoteDto[] {
  if (savedNotes.length === 0) return items;
  const latestById = new Map(savedNotes.map((note) => [note.id, note]));
  return items.map((item) => {
    const saved = latestById.get(item.id);
    return saved ? noteAsListPreview(saved, previewChars) : item;
  });
}
