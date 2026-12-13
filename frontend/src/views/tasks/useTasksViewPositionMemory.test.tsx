import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useStore } from '../../lib/store';
import { INITIAL_TASKS_VIEW_POSITION } from './tasksStoreSlice';
import { TASKS_SCROLL_SAVE_DELAY_MS, useTasksViewPositionMemory } from './useTasksViewPositionMemory';

const BOOK_A = { name: 'A', path: '/tmp/book-a', book_id: 'a', open_warning: null };
const BOOK_B = { name: 'B', path: '/tmp/book-b', book_id: 'b', open_warning: null };

function PositionHarness({ panes, shownPanesKey = 'board:todo' }: { panes: string[]; shownPanesKey?: string }) {
  const { rootRef, attachPane } = useTasksViewPositionMemory(true, shownPanesKey);
  return (
    <div ref={rootRef}>
      {panes.map((paneId) => (
        <div key={paneId} data-testid={paneId} ref={attachPane(paneId)}>
          <div data-task-id={`card-${paneId}`}><button type="button">open {paneId}</button></div>
        </div>
      ))}
    </div>
  );
}

const pane = (paneId: string) => screen.getByTestId(paneId);

function scrollPane(paneId: string, scrollTop: number) {
  pane(paneId).scrollTop = scrollTop;
  fireEvent.scroll(pane(paneId));
}

const savedOffsets = () => useStore.getState().tasksViewPosition.scrollTopByPane;

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  useStore.setState({ book: BOOK_A, tasksViewPosition: INITIAL_TASKS_VIEW_POSITION });
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe('useTasksViewPositionMemory', () => {
  it('saves offsets once scrolling pauses, without waiting for the view to close', () => {
    render(<PositionHarness panes={['list']} />);
    scrollPane('list', 400);
    expect(savedOffsets().list).toBeUndefined();
    act(() => { vi.advanceTimersByTime(TASKS_SCROLL_SAVE_DELAY_MS); });
    expect(savedOffsets().list).toBe(400);
  });

  it('restores a pane every time it attaches again in the same mount (List, Board, List)', () => {
    const view = render(<PositionHarness panes={['list']} />);
    scrollPane('list', 500);
    view.rerender(<PositionHarness panes={['board:todo']} />);
    view.rerender(<PositionHarness panes={['list']} />);
    expect(pane('list').scrollTop).toBe(500);
  });

  it('gives a phone column its offset back when it is shown again', () => {
    const view = render(<PositionHarness panes={['board:todo', 'board:active']} shownPanesKey="board:todo" />);
    scrollPane('board:todo', 300);
    view.rerender(<PositionHarness panes={['board:todo', 'board:active']} shownPanesKey="board:active" />);
    // display: none drops the offset; nothing reports that as a scroll.
    pane('board:todo').scrollTop = 0;
    view.rerender(<PositionHarness panes={['board:todo', 'board:active']} shownPanesKey="board:todo" />);
    expect(pane('board:todo').scrollTop).toBe(300);
  });

  it('hands the current offset to a view remounted in the same commit', () => {
    const view = render(<PositionHarness key="first" panes={['list']} />);
    scrollPane('list', 100);
    view.rerender(<PositionHarness key="second" panes={['list']} />);
    expect(pane('list').scrollTop).toBe(100);
  });

  it('never writes into another book after a book switch', () => {
    const view = render(<PositionHarness panes={['list']} />);
    scrollPane('list', 1200);
    act(() => { useStore.setState({ book: BOOK_B, tasksViewPosition: INITIAL_TASKS_VIEW_POSITION }); });
    view.unmount();
    act(() => { vi.runOnlyPendingTimers(); });
    expect(savedOffsets()).toEqual({});
  });

  it('refocuses the opened card on return from it, but not on a later remount', () => {
    useStore.setState({ tasksViewPosition: { ...INITIAL_TASKS_VIEW_POSITION, focusedTaskId: 'card-list' } });
    const view = render(<PositionHarness key="return" panes={['list']} />);
    expect(document.activeElement?.textContent).toBe('open list');
    expect(useStore.getState().tasksViewPosition.focusedTaskId).toBeNull();
    (document.activeElement as HTMLElement).blur();
    view.rerender(<PositionHarness key="external-change" panes={['list']} />);
    expect(document.activeElement).toBe(document.body);
  });
});
