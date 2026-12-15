// A passage opens its note on a plain click or Enter, and never when the click was about
// selecting text. The click gate is mounted the way WindowedBookDocument mounts it.
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { useRef } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { BookBlockView } from './BookBlockView';
import type { BookBlock } from './bookBlocks';
import { PROSE_CLICK_CONFIG, useProseClickGate } from './useProseClickGate';

vi.mock('../../lib/api', () => ({
  api: { renderNoteMarkdown: vi.fn(async ({ markdown }: { markdown: string }) => `<p>${markdown}</p>`) },
}));
vi.mock('../../components/Icon', () => ({ Icon: () => null }));

const FENCED_BODY = '```\n# Heading\n\nA whole note stored as code.\n```';

function paragraphOf(body: string): BookBlock {
  return {
    kind: 'paragraph',
    key: 'note-n1',
    notes: [{
      kind: 'note', id: 'n1', title: 'First note', summary: '', body,
      join: 'new_paragraph', list_depth: 0, indented: false, numbered: false, pin_locked: false,
    }],
  };
}

const onOpenNote = vi.fn();

function Prose({ body }: { body: string }) {
  const proseRef = useRef<HTMLDivElement>(null);
  const { onPointerDownCapture, openOnPlainClick } = useProseClickGate(proseRef);
  return (
    <div ref={proseRef} onPointerDownCapture={onPointerDownCapture}>
      <BookBlockView
        block={paragraphOf(body)} onOpenNote={onOpenNote} onOpenCategory={() => {}} openOnPlainClick={openOnPlainClick}
      />
    </div>
  );
}

async function renderProse(body = 'A note body to read.') {
  const view = render(<Prose body={body} />);
  await act(async () => { await vi.advanceTimersByTimeAsync(0); });
  return view;
}
const noteElement = () => screen.getByRole('article', { name: 'First note' });
const pressMouse = (clickCount = 1) => {
  fireEvent.pointerDown(noteElement());
  fireEvent.click(noteElement(), { detail: clickCount });
};
const selectNoteText = () => window.getSelection()!.selectAllChildren(noteElement().querySelector('.bv-rendered-note')!);
const waitForSecondPress = () => act(() => { vi.advanceTimersByTime(PROSE_CLICK_CONFIG.secondPressWaitMs); });

beforeEach(() => {
  vi.useFakeTimers();
  onOpenNote.mockReset();
  window.getSelection()?.removeAllRanges();
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe('BookBlockView', () => {
  it('typesets a rendered note with the shared prose stylesheet', async () => {
    const { container } = await renderProse();
    expect(container.querySelector('.bv-rendered-note')?.classList.contains('prose')).toBe(true);
  });

  it('opens on a plain click once a double-click is ruled out', async () => {
    await renderProse();
    pressMouse();
    expect(onOpenNote).not.toHaveBeenCalled();
    waitForSecondPress();
    expect(onOpenNote).toHaveBeenCalledExactlyOnceWith('n1');
  });

  it('does not open when the click ends a selection, or only dismisses one', async () => {
    await renderProse();
    fireEvent.pointerDown(noteElement());
    selectNoteText();
    fireEvent.click(noteElement(), { detail: 1 });
    waitForSecondPress();

    fireEvent.pointerDown(noteElement());
    window.getSelection()!.removeAllRanges();
    fireEvent.click(noteElement(), { detail: 1 });
    waitForSecondPress();
    expect(onOpenNote).not.toHaveBeenCalled();

    pressMouse();
    waitForSecondPress();
    expect(onOpenNote).toHaveBeenCalledTimes(1);
  });

  it('does not open on a double-click that selects a word', async () => {
    await renderProse();
    pressMouse();
    fireEvent.pointerDown(noteElement());
    selectNoteText();
    fireEvent.click(noteElement(), { detail: 2 });
    waitForSecondPress();
    expect(onOpenNote).not.toHaveBeenCalled();
  });

  it('forgets a pending open when Book View is left', async () => {
    const { unmount } = await renderProse();
    pressMouse();
    unmount();
    waitForSecondPress();
    expect(onOpenNote).not.toHaveBeenCalled();
  });

  it.each([
    ['a press elsewhere on the page', () => fireEvent.pointerDown(document.body)],
    ['a key', () => fireEvent.keyDown(document.body, { key: 'PageDown' })],
  ])('forgets a pending open after %s', async (_name, actElsewhere) => {
    await renderProse();
    pressMouse();
    actElsewhere();
    waitForSecondPress();
    expect(onOpenNote).not.toHaveBeenCalled();
  });

  it('never names an untitled note by its hidden text', () => {
    const block = paragraphOf('%%check this with Ana%%\nThe answer is ||forty-two||.');
    if (block.kind === 'paragraph') block.notes[0].title = '';
    render(<BookBlockView block={block} onOpenNote={onOpenNote} onOpenCategory={() => {}} openOnPlainClick={() => {}} />);
    expect(screen.getByRole('article').getAttribute('aria-label')).toBe('The answer is ….');
  });

  it('opens on Enter only when the note itself has focus', async () => {
    await renderProse(FENCED_BODY);
    const repair = screen.getByRole('button', { name: 'Open source to repair' });
    fireEvent.keyDown(repair, { key: 'Enter' });
    expect(onOpenNote).not.toHaveBeenCalled();
    fireEvent.keyDown(noteElement(), { key: 'Enter' });
    expect(onOpenNote).toHaveBeenCalledExactlyOnceWith('n1');
  });

  it('opens at once from Open note and from the repair button, even with text selected', async () => {
    await renderProse(FENCED_BODY);
    window.getSelection()!.selectAllChildren(noteElement());
    fireEvent.click(screen.getByRole('button', { name: 'Open note: First note' }), { detail: 1 });
    fireEvent.click(screen.getByRole('button', { name: 'Open source to repair' }), { detail: 1 });
    expect(onOpenNote.mock.calls).toEqual([['n1'], ['n1', 'source']]);
  });
});
