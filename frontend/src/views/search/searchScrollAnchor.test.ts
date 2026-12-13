import { afterEach, describe, expect, it } from 'vitest';
import {
  captureTopVisibleRowAnchor, restoreScrollAnchor, SEARCH_RESULT_NOTE_ID_ATTRIBUTE, updatedResultsWouldMoveShownRows,
} from './useSearchResultsStability';

const CONTAINER_TOP_PX = 100;
const ROW_HEIGHT_PX = 80;

/** jsdom lays nothing out: each row's rect follows its order and the container's scrollTop. */
function buildList(noteIds: string[], scrollTop: number): HTMLElement {
  const container = document.createElement('div');
  container.getBoundingClientRect = () => ({ top: CONTAINER_TOP_PX } as DOMRect);
  container.scrollTop = scrollTop;
  for (const noteId of noteIds) {
    const row = document.createElement('li');
    row.setAttribute(SEARCH_RESULT_NOTE_ID_ATTRIBUTE, noteId);
    row.getBoundingClientRect = () => {
      const order = [...container.children].indexOf(row);
      const top = CONTAINER_TOP_PX + order * ROW_HEIGHT_PX - container.scrollTop;
      return { top, bottom: top + ROW_HEIGHT_PX } as DOMRect;
    };
    container.append(row);
  }
  document.body.append(container);
  return container;
}

function reorder(container: HTMLElement, noteIds: string[]) {
  const rowsById = new Map([...container.children].map((row) => [row.getAttribute(SEARCH_RESULT_NOTE_ID_ATTRIBUTE), row]));
  for (const noteId of noteIds) container.append(rowsById.get(noteId)!);
}

afterEach(() => {
  document.body.replaceChildren();
});

describe('search scroll anchor', () => {
  it('keeps the top visible row at the same offset when the rows above it re-rank', () => {
    const scrolledIntoSecondRowPx = ROW_HEIGHT_PX + 30;
    const container = buildList(['a', 'b', 'c', 'd'], scrolledIntoSecondRowPx);
    const anchor = captureTopVisibleRowAnchor(container);
    expect(anchor).toEqual({ noteId: 'b', offsetFromContainerTopPx: -30 });

    reorder(container, ['d', 'c', 'a', 'b']);
    restoreScrollAnchor(container, anchor!);
    const rowB = container.querySelector(`[${SEARCH_RESULT_NOTE_ID_ATTRIBUTE}="b"]`)!;
    expect(rowB.getBoundingClientRect().top - CONTAINER_TOP_PX).toBe(-30);
  });

  it('takes no anchor at the very top, so the new best match leads', () => {
    expect(captureTopVisibleRowAnchor(buildList(['a', 'b'], 0))).toBeNull();
  });

  it('leaves the scroll when the anchored note is no longer listed', () => {
    const container = buildList(['a', 'b'], ROW_HEIGHT_PX);
    restoreScrollAnchor(container, { noteId: 'gone', offsetFromContainerTopPx: 0 });
    expect(container.scrollTop).toBe(ROW_HEIGHT_PX);
  });
});

describe('updatedResultsWouldMoveShownRows', () => {
  it('is false when rows are only appended below or unchanged', () => {
    expect(updatedResultsWouldMoveShownRows(['a', 'b'], ['a', 'b', 'c'])).toBe(false);
    expect(updatedResultsWouldMoveShownRows(['a', 'b'], ['a', 'b'])).toBe(false);
    expect(updatedResultsWouldMoveShownRows([], ['a'])).toBe(false);
  });

  it('is true when a shown row changes slot or leaves', () => {
    expect(updatedResultsWouldMoveShownRows(['a', 'b'], ['b', 'a'])).toBe(true);
    expect(updatedResultsWouldMoveShownRows(['a', 'b', 'c'], ['a', 'c'])).toBe(true);
    expect(updatedResultsWouldMoveShownRows(['a', 'b'], ['a'])).toBe(true);
  });
});
