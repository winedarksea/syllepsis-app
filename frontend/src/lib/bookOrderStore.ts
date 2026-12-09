// The book's note order (id, title, summary line), cached so Prev/Next can find neighbours without
// a backend call. `note_neighbors` ran the whole Book View on every note switch, which took seconds
// on a low-end phone with a big book and held the book lock while the next note's body waited.
//
// Freshness is tracked with an explicit "structure may have changed" revision: anything that can
// reorder, add, remove or hide notes bumps it (an order-changing save, a merge/split/placement, an
// external change, a category edit, leaving a view that writes). A stale order keeps serving
// neighbours (almost always still right) while the editor refetches it off the switch path.

import { create } from 'zustand';
import { api } from './api';
import { useStore } from './store';
import type { Category, NoteDto, NoteNeighborSummary, NoteNeighbors, RenderItem } from '../types';

interface BookOrderState {
  /** Book the cached order belongs to; an order for another book is never served. */
  bookPath: string | null;
  order: NoteNeighborSummary[] | null;
  /** `structureRevision` when the cached order was read. */
  orderStructureRevision: number;
  structureRevision: number;
}

export const useBookOrderStore = create<BookOrderState>(() => ({
  bookPath: null,
  order: null,
  orderStructureRevision: -1,
  structureRevision: 0,
}));

/** Something may have reordered, added, removed or hidden notes: the cached order is stale. */
export function noteStructureMayHaveChanged() {
  useBookOrderStore.setState((state) => ({ structureRevision: state.structureRevision + 1 }));
}

/** Whether the cached order is current for `bookPath`. */
export function bookOrderIsFresh(state: BookOrderState, bookPath: string | null): boolean {
  return bookPath !== null
    && state.bookPath === bookPath
    && state.order !== null
    && state.orderStructureRevision === state.structureRevision;
}

function storeOrder(bookPath: string, order: NoteNeighborSummary[], readAtStructureRevision: number) {
  // Still the open book? A switch mid-fetch must not install the old book's order.
  if (useStore.getState().book?.path !== bookPath) return;
  useBookOrderStore.setState({ bookPath, order, orderStructureRevision: readAtStructureRevision });
}

/** Reads the order from the backend (a whole-book pass: call it off the note-switch path). */
export async function refreshBookOrder(bookPath: string): Promise<void> {
  // Taken before the read, so a change during it leaves the result marked stale.
  const readAtStructureRevision = useBookOrderStore.getState().structureRevision;
  const order = await api.bookOrder();
  storeOrder(bookPath, order, readAtStructureRevision);
}

/** Same cap as core `book_order` (NOTE_TITLE_ENTRY_BODY_LINE_MAX_CHARS), so a seeded order and a
 * fetched one carry identical labels. */
const BOOK_ORDER_SUMMARY_MAX_CHARS = 120;

function summaryLabel(summary: string): string {
  return Array.from(summary.split('\n')[0] ?? '').slice(0, BOOK_ORDER_SUMMARY_MAX_CHARS).join('');
}

/** Book View already holds the whole order; caching it spares the editor its own read. */
export function seedBookOrderFromBookView(bookPath: string, items: RenderItem[], readAtStructureRevision: number) {
  const order: NoteNeighborSummary[] = [];
  for (const item of items) {
    if (item.kind !== 'note') continue;
    order.push({ id: item.id, title: item.title, summary: summaryLabel(item.summary) });
  }
  storeOrder(bookPath, order, readAtStructureRevision);
}

/** The notes before and after `noteId`; none when it is not in the order (an unsorted note). */
export function neighborsInBookOrder(order: NoteNeighborSummary[], noteId: string): NoteNeighbors {
  const index = order.findIndex((entry) => entry.id === noteId);
  if (index < 0) return { previous: null, next: null };
  return { previous: order[index - 1] ?? null, next: order[index + 1] ?? null };
}

function sameStrings(a: readonly string[], b: readonly string[]): boolean {
  return a.length === b.length && a.every((value, index) => value === b[index]);
}

/** After an editor save: a change to where the note sits or whether it shows marks the order
 * stale; a title or summary change is patched in place (labels only, the order is unchanged). */
export function recordSavedNoteInBookOrder(before: NoteDto, after: NoteDto) {
  const lifecycleBefore = before.metadata.lifecycle ?? {};
  const lifecycleAfter = after.metadata.lifecycle ?? {};
  const placementOrVisibilityChanged = JSON.stringify(before.prior ?? null) !== JSON.stringify(after.prior ?? null)
    || !sameStrings(before.categories, after.categories)
    || !!lifecycleBefore.archived !== !!lifecycleAfter.archived
    || !!lifecycleBefore.hidden !== !!lifecycleAfter.hidden
    || (lifecycleBefore.marked_for_deletion_at ?? null) !== (lifecycleAfter.marked_for_deletion_at ?? null);
  if (placementOrVisibilityChanged) {
    noteStructureMayHaveChanged();
    return;
  }
  if (before.title === after.title && before.summary === after.summary) return;
  useBookOrderStore.setState((state) => {
    if (!state.order) return {};
    const summaryLine = after.pin_locked ? '' : summaryLabel(after.summary);
    return {
      order: state.order.map((entry) => (
        entry.id === after.id ? { ...entry, title: after.title, summary: summaryLine } : entry
      )),
    };
  });
}

/** The category fields that decide chapter order and which notes a category hides. */
function categoryOrderSignature(categories: Category[]): string {
  return categories
    .map((category) => [category.name, category.parent ?? '', category.hide_tagged_notes ? 1 : 0].join('\u0000'))
    .join('\u0001');
}

// A category edit (from the sidebar too, not only from a view the workspace watches) can move
// chapters or hide notes, so a change in the fields that matter marks the order stale.
let lastCategoryOrderSignature = categoryOrderSignature(useStore.getState().categories);
useStore.subscribe((state) => {
  const signature = categoryOrderSignature(state.categories);
  if (signature === lastCategoryOrderSignature) return;
  lastCategoryOrderSignature = signature;
  noteStructureMayHaveChanged();
});
