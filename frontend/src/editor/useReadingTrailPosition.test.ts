import { renderHook } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { EMPTY_READING_TRAIL, readOpenNotePosition } from '../lib/readingTrail';
import { useStore } from '../lib/store';
import { UNTITLED_DISPLAY_TITLE } from '../lib/utils';
import { useReadingTrailPosition, type ReadingTrailPositionSource } from './useReadingTrailPosition';

/** For the tests that name the note by its title. */
const readBody = () => '';

describe('useReadingTrailPosition', () => {
  afterEach(() => {
    document.body.replaceChildren();
    vi.useRealTimers();
    useStore.setState({ readingTrail: EMPTY_READING_TRAIL });
  });

  it('reports the live mode and title of the mounted note, and stops on unmount', () => {
    const { rerender, unmount } = renderHook((source: ReadingTrailPositionSource) => useReadingTrailPosition(source), {
      initialProps: { noteId: 'journal', mode: 'edit', title: 'Field journal', readBody },
    });
    rerender({ noteId: 'journal', mode: 'read', title: 'Field journal, day 14', readBody });
    expect(readOpenNotePosition('journal')).toMatchObject({ mode: 'read', title: 'Field journal, day 14' });
    expect(readOpenNotePosition('other')).toBeNull();
    unmount();
    expect(readOpenNotePosition('journal')).toBeNull();
  });

  it('names an untitled note as its list row does, but a PIN-locked one by its title alone', () => {
    const untitled: ReadingTrailPositionSource = { noteId: 'pump', mode: 'read', title: 'New Note', summary: '', readBody: () => 'Pump calibration notes\nStep 1' };
    const { rerender } = renderHook((source: ReadingTrailPositionSource) => useReadingTrailPosition(source), {
      initialProps: untitled,
    });
    expect(readOpenNotePosition('pump')?.title).toBe('Pump calibration notes');
    rerender({ ...untitled, pinLocked: true });
    expect(readOpenNotePosition('pump')?.title).toBe(UNTITLED_DISPLAY_TITLE);
  });

  it('takes the scroll Back recorded for this note once, and restores it', () => {
    vi.useFakeTimers({ toFake: ['requestAnimationFrame', 'cancelAnimationFrame', 'performance'] });
    const root = document.createElement('div');
    root.className = 'editor-container';
    const readWrap = document.createElement('div');
    readWrap.className = 'editor-read-wrap';
    Object.defineProperty(readWrap, 'scrollHeight', { value: 3000 });
    Object.defineProperty(readWrap, 'clientHeight', { value: 500 });
    root.append(readWrap);
    document.body.append(root);
    useStore.setState({
      readingTrail: { entries: [], scrollToRestore: { noteId: 'journal', scrollOffsets: { '.editor-read-wrap': 1654 } } },
    });

    renderHook(() => useReadingTrailPosition({ noteId: 'journal', mode: 'read', title: 'Field journal', readBody }));
    vi.advanceTimersToNextFrame();

    expect(readWrap.scrollTop).toBe(1654);
    expect(useStore.getState().readingTrail.scrollToRestore).toBeNull();
  });
});
