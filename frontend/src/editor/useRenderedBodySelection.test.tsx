import { cleanup, fireEvent, render, renderHook } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { useRenderedBodySelection } from './useRenderedBodySelection';

afterEach(cleanup);

function renderSurface() {
  render(
    <div>
      <input aria-label="Title" />
      <div className="editor-read-body"><p>Trial 14 notes and more</p></div>
      <div className="overflow-menu"><button type="button">More</button></div>
    </div>,
  );
  const paragraph = document.querySelector('.editor-read-body p')!;
  const { result } = renderHook(() => useRenderedBodySelection());
  return { paragraph, readSelection: result.current };
}

function selectText(node: Node, start: number, end: number) {
  const range = document.createRange();
  range.setStart(node, start);
  range.setEnd(node, end);
  const selection = document.getSelection()!;
  selection.removeAllRanges();
  selection.addRange(range);
  document.dispatchEvent(new Event('selectionchange'));
}

function selectOutsideBody(element: Element) {
  fireEvent.pointerDown(element);
  const selection = document.getSelection()!;
  selection.removeAllRanges();
  selection.collapse(element, 0);
  document.dispatchEvent(new Event('selectionchange'));
}

describe('useRenderedBodySelection', () => {
  it('keeps the body selection across a More-menu click', () => {
    const { paragraph, readSelection } = renderSurface();
    selectText(paragraph.firstChild!, 0, 'Trial 14 notes'.length);

    selectOutsideBody(document.querySelector('.overflow-menu button')!);

    expect(readSelection()).toBe('Trial 14 notes');
  });

  it('forgets the body selection once the selection moves to the title field', () => {
    const { paragraph, readSelection } = renderSurface();
    selectText(paragraph.firstChild!, 0, 'Trial 14 notes'.length);

    selectOutsideBody(document.querySelector('input')!.parentElement!);

    expect(readSelection()).toBe('');
  });

  it('forgets the body selection when it collapses inside the body', () => {
    const { paragraph, readSelection } = renderSurface();
    selectText(paragraph.firstChild!, 0, 'Trial 14 notes'.length);

    selectText(paragraph.firstChild!, 3, 3);

    expect(readSelection()).toBe('');
  });
});
