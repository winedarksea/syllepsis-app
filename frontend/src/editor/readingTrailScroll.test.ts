import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  applyReachableScrollOffsets, captureEditorScrollOffsets, READING_TRAIL_SCROLL_RESTORE_WINDOW_MS,
  restoreEditorScrollOffsets,
} from './readingTrailScroll';

function scroller(className: string, scrollHeight: number, clientHeight: number, scrollTop = 0) {
  const element = document.createElement('div');
  element.className = className;
  Object.defineProperty(element, 'scrollHeight', { configurable: true, value: scrollHeight });
  Object.defineProperty(element, 'clientHeight', { configurable: true, value: clientHeight });
  element.scrollTop = scrollTop;
  return element;
}

function editorRoot(...children: HTMLElement[]) {
  const root = document.createElement('div');
  root.className = 'editor-container';
  root.append(...children);
  document.body.append(root);
  return root;
}

describe('reading trail scroll', () => {
  afterEach(() => {
    document.body.replaceChildren();
    vi.useRealTimers();
  });

  it('records only the scrollers that are scrolled', () => {
    const root = editorRoot(scroller('editor-content', 900, 300, 0), scroller('editor-read-wrap', 4000, 600, 1654));
    expect(captureEditorScrollOffsets(root)).toEqual({ '.editor-read-wrap': 1654 });
    expect(captureEditorScrollOffsets(null)).toEqual({});
  });

  it('waits for content tall enough, then applies, and clamps once the window ends', () => {
    const readWrap = scroller('editor-read-wrap', 700, 600);
    const root = editorRoot(readWrap);
    const offsets = { '.editor-read-wrap': 1654 };
    expect(applyReachableScrollOffsets(root, offsets, false)).toEqual(offsets);
    expect(readWrap.scrollTop).toBe(0);
    expect(applyReachableScrollOffsets(root, offsets, true)).toEqual({});
    Object.defineProperty(readWrap, 'scrollHeight', { configurable: true, value: 4000 });
    expect(applyReachableScrollOffsets(root, offsets, false)).toEqual({});
    expect(readWrap.scrollTop).toBe(1654);
  });

  it('restores over animation frames until the rendered note is tall enough', () => {
    vi.useFakeTimers({ toFake: ['requestAnimationFrame', 'cancelAnimationFrame', 'performance'] });
    const readWrap = scroller('editor-read-wrap', 600, 600);
    editorRoot(readWrap);
    restoreEditorScrollOffsets({ '.editor-read-wrap': 1200 });
    vi.advanceTimersToNextFrame();
    expect(readWrap.scrollTop).toBe(0);
    Object.defineProperty(readWrap, 'scrollHeight', { configurable: true, value: 3000 });
    vi.advanceTimersToNextFrame();
    expect(readWrap.scrollTop).toBe(1200);
  });

  it('stops trying after the restore window and can be cancelled', () => {
    vi.useFakeTimers({ toFake: ['requestAnimationFrame', 'cancelAnimationFrame', 'performance'] });
    const readWrap = scroller('editor-read-wrap', 600, 600);
    editorRoot(readWrap);
    const cancel = restoreEditorScrollOffsets({ '.editor-read-wrap': 1200 });
    cancel();
    vi.advanceTimersByTime(READING_TRAIL_SCROLL_RESTORE_WINDOW_MS * 2);
    expect(readWrap.scrollTop).toBe(0);
  });
});
