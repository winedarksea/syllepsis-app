// Per-view sort preference in localStorage. A missing, corrupt or out-of-date stored value reads as
// the view's default rather than throwing: a sort order is cosmetic and must never block a list.

import { useCallback, useState } from 'react';
import {
  DEFAULT_LIST_SORT_ORDER_BY_VIEW,
  isListSortDirection,
  isListSortField,
  type ListSortOrder,
  type ListSortView,
} from './listSortOrder';

export const LIST_SORT_STORAGE_KEYS: Record<ListSortView, string> = {
  notebox: 'syllepsis.listSort.notebox',
  category: 'syllepsis.listSort.category',
};

export type ListSortPreferenceStorage = Pick<Storage, 'getItem' | 'setItem'>;

/** localStorage, or null where access throws (privacy modes, sandboxed WebViews). */
function browserLocalStorage(): ListSortPreferenceStorage | null {
  try {
    return globalThis.localStorage ?? null;
  } catch {
    return null;
  }
}

function parseStoredListSortOrder(raw: string | null): ListSortOrder | null {
  if (raw === null) return null;
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return null;
  }
  if (typeof parsed !== 'object' || parsed === null) return null;
  const { field, direction } = parsed as Record<string, unknown>;
  return isListSortField(field) && isListSortDirection(direction) ? { field, direction } : null;
}

export function readListSortPreference(
  view: ListSortView,
  storage: ListSortPreferenceStorage | null = browserLocalStorage(),
): ListSortOrder {
  let raw: string | null;
  try {
    raw = storage?.getItem(LIST_SORT_STORAGE_KEYS[view]) ?? null;
  } catch {
    raw = null;
  }
  return parseStoredListSortOrder(raw) ?? DEFAULT_LIST_SORT_ORDER_BY_VIEW[view];
}

/** Best effort: a full or blocked storage only means the choice is not remembered next time. */
export function writeListSortPreference(
  view: ListSortView,
  order: ListSortOrder,
  storage: ListSortPreferenceStorage | null = browserLocalStorage(),
): void {
  try {
    storage?.setItem(LIST_SORT_STORAGE_KEYS[view], JSON.stringify({ field: order.field, direction: order.direction }));
  } catch {
    // Not remembered; the in-memory order still applies for this session.
  }
}

/** The view's sort order; setting it also persists it. Re-reads storage when `view` changes, so one
 * view's order is never shown for, or written under, another view's key. */
export function useListSortPreference(view: ListSortView): [ListSortOrder, (order: ListSortOrder) => void] {
  const [orderForView, setOrderForView] = useState(() => ({ view, order: readListSortPreference(view) }));
  let current = orderForView;
  if (orderForView.view !== view) {
    // Adjusting state during render (React's documented pattern) avoids one frame with the stale order.
    current = { view, order: readListSortPreference(view) };
    setOrderForView(current);
  }
  const setOrder = useCallback((next: ListSortOrder) => {
    setOrderForView({ view, order: next });
    writeListSortPreference(view, next);
  }, [view]);
  return [current.order, setOrder];
}
