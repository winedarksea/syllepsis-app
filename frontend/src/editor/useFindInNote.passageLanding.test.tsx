// Search "Open here": once the body loads, Find opens on the passage's match without taking focus;
// a passage no longer in the note opens nothing and says so.

import { act, cleanup, renderHook } from '@testing-library/react';
import { createRef } from 'react';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { useStore } from '../lib/store';
import { useToastStore } from '../lib/toastStore';
import type { SearchPassageLanding } from '../lib/searchPassageLanding';
import { useFindInNote } from './useFindInNote';
import { PASSAGE_NO_LONGER_IN_NOTE_MESSAGE } from './usePassageLanding';
import { findMatchCountLabel } from './EditorChrome';

const NOTE_ID = 'journal';
const BODY = '## Trial 14\n\nIts mounting angle slipped.\n\n## Trial 17\n\nChecked the mounting angle again.\n';
const SECOND_PASSAGE: SearchPassageLanding = {
  quote: 'Checked the mounting angle again.', heading: 'Trial 17', findPattern: 'mounting angle',
};

function renderFind(initial: { bodyLoaded: boolean; readModeText: string }) {
  return renderHook((props: { bodyLoaded: boolean; readModeText: string }) => useFindInNote({
    noteId: NOTE_ID, mode: 'read', rawText: props.readModeText, editModeSearchText: props.readModeText,
    readModeText: props.readModeText, rawTextareaRef: createRef<HTMLTextAreaElement>(),
    rawTextRef: { current: props.readModeText }, bodyLoaded: props.bodyLoaded,
  }), { initialProps: initial });
}

beforeEach(() => {
  useToastStore.getState().dismissAllToasts();
});

afterEach(() => {
  cleanup();
  useStore.setState({ editorPassageLandingRequest: null });
});

describe('useFindInNote passage landing', () => {
  it('waits for the body, then opens Find on the second match without focusing the input', () => {
    useStore.setState({ editorPassageLandingRequest: { noteId: NOTE_ID, landing: SECOND_PASSAGE } });
    const { result, rerender } = renderFind({ bodyLoaded: false, readModeText: '' });
    expect(result.current.findOpen).toBe(false);
    expect(useStore.getState().editorPassageLandingRequest).toBeNull();

    rerender({ bodyLoaded: true, readModeText: BODY });
    expect(result.current.findOpen).toBe(true);
    const { pattern, matchCount, matchIndex, autoFocus } = result.current.findBarProps;
    expect(findMatchCountLabel(pattern, matchCount, matchIndex)).toBe('2 of 2');
    expect(autoFocus).toBe(false);
    expect(useToastStore.getState().queuedToasts).toEqual([]);
  });

  it('opens at the top with a notice when the quote is gone', () => {
    useStore.setState({
      editorPassageLandingRequest: { noteId: NOTE_ID, landing: { ...SECOND_PASSAGE, quote: 'A deleted sentence.' } },
    });
    const { result } = renderFind({ bodyLoaded: true, readModeText: BODY });
    expect(result.current.findOpen).toBe(false);
    expect(result.current.findBarProps.pattern).toBe('');
    expect(useToastStore.getState().queuedToasts.map((toast) => toast.message)).toEqual([PASSAGE_NO_LONGER_IN_NOTE_MESSAGE]);
  });

  it('ignores and drops a request meant for another note', () => {
    useStore.setState({ editorPassageLandingRequest: { noteId: 'other', landing: SECOND_PASSAGE } });
    const { result } = renderFind({ bodyLoaded: true, readModeText: BODY });
    expect(result.current.findOpen).toBe(false);
    expect(useStore.getState().editorPassageLandingRequest).toBeNull();
  });

  it('focuses the input again when the reader opens Find themselves', () => {
    useStore.setState({ editorPassageLandingRequest: { noteId: NOTE_ID, landing: SECOND_PASSAGE } });
    const { result } = renderFind({ bodyLoaded: true, readModeText: BODY });
    act(() => result.current.toggleFind());
    act(() => result.current.toggleFind());
    expect(result.current.findOpen).toBe(true);
    expect(result.current.findBarProps.autoFocus).toBe(true);
  });
});

describe('findMatchCountLabel', () => {
  it('reads "n of m", says when nothing matches, and is empty with no pattern', () => {
    expect(findMatchCountLabel('angle', 2, 0)).toBe('1 of 2');
    expect(findMatchCountLabel('angle', 0, 0)).toBe('No matches');
    expect(findMatchCountLabel('  ', 0, 0)).toBe('');
  });
});
