// Search "Open here": once the body is rendered, the passage is marked and Find opens on its match
// without taking focus, counted and highlighted in the rendered text; a range the note no longer
// fits lands by the quote alone; a passage no longer in the note opens nothing and says so;
// Cmd/Ctrl+F then focuses the open Find bar.

import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { createRef } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { isApplePlatform } from '../lib/appShortcuts';
import { useStore } from '../lib/store';
import { useToastStore } from '../lib/toastStore';
import type { SearchPassageLanding } from '../lib/searchPassageLanding';
import { MarkdownRenderer } from '../components/MarkdownRenderer';
import { useFindInNote } from './useFindInNote';
import { PASSAGE_NO_LONGER_IN_NOTE_MESSAGE } from './usePassageLanding';
import { FindBar, findMatchCountLabel } from './EditorChrome';
import { renderMiniMarkdown } from '../test/miniMarkdownRenderer';
import { passageLocationOf } from '../test/passageLocationFixture';

/** Read mode's renderer output per markdown, as the backend would render it; other markdown (the
 * landing's sentinel-marked render) goes through the mini renderer. */
const RENDERED_HTML = new Map<string, string>();
vi.mock('../lib/api', () => ({
  api: {
    renderNoteMarkdown: vi.fn(async ({ markdown }: { markdown: string }) => RENDERED_HTML.get(markdown) ?? renderMiniMarkdown(markdown)),
  },
}));

const NOTE_ID = 'journal';
const BODY = '## Trial 14\n\nIts mounting angle slipped.\n\n## Trial 17\n\nChecked the mounting angle again.\n';
RENDERED_HTML.set(BODY, '<h2>Trial 14</h2>\n<p>Its mounting angle slipped.</p>\n<h2>Trial 17</h2>\n<p>Checked the mounting angle again.</p>');
const SECOND_PASSAGE: SearchPassageLanding = {
  quote: 'Checked the mounting angle again.', heading: 'Trial 17',
  excerpt: 'Checked the mounting angle again.', findPattern: 'mounting angle', passageLocation: null,
};
// The raw markdown holds "angle" twice (link URL, sentence); the rendered page once.
const BODY_WITH_LINK = 'See [source](https://example.com/angle).\n\n## Trial 17\n\nMounting angle was 30 degrees.\n';
RENDERED_HTML.set(BODY_WITH_LINK, '<p>See <a href="https://example.com/angle">source</a>.</p>\n<h2>Trial 17</h2>\n<p>Mounting angle was 30 degrees.</p>');

function ReadModeFind({ body, bodyLoaded }: { body: string; bodyLoaded: boolean }) {
  const find = useFindInNote({
    noteId: NOTE_ID, mode: 'read', rawText: body, readModeText: body,
    rawTextareaRef: createRef<HTMLTextAreaElement>(), rawTextRef: { current: body }, bodyLoaded,
  });
  return (
    <>
      <button type="button" onClick={find.toggleFind}>Find</button>
      {find.findOpen && <FindBar {...find.findBarProps} />}
      <MarkdownRenderer markdown={body} className="read-body" {...find.readModeFindProps} />
    </>
  );
}

function requestLanding(landing: SearchPassageLanding, noteId = NOTE_ID) {
  useStore.setState({ editorPassageLandingRequest: { noteId, landing } });
}

beforeEach(() => {
  useToastStore.getState().dismissAllToasts();
  Element.prototype.scrollIntoView = vi.fn();
});

afterEach(() => {
  cleanup();
  useStore.setState({ editorPassageLandingRequest: null });
});

describe('useFindInNote passage landing', () => {
  it('waits for the rendered body, then opens Find on the second match without focusing the input', async () => {
    requestLanding(SECOND_PASSAGE);
    const view = render(<ReadModeFind body="" bodyLoaded={false} />);
    expect(screen.queryByLabelText('Find in note')).toBeNull();
    expect(useStore.getState().editorPassageLandingRequest).toBeNull();

    view.rerender(<ReadModeFind body={BODY} bodyLoaded />);
    await waitFor(() => expect(screen.getByRole('status').textContent).toBe('2 of 2'));
    expect(document.activeElement).not.toBe(screen.getByLabelText('Find in note'));
    expect(view.container.querySelector('.note-find-hit.active')?.parentElement?.textContent)
      .toBe('Checked the mounting angle again.');
    expect(useToastStore.getState().queuedToasts).toEqual([]);
  });

  it('marks the whole passage and keeps the mark until Find closes', async () => {
    requestLanding({ ...SECOND_PASSAGE, passageLocation: passageLocationOf(BODY, SECOND_PASSAGE.quote) });
    const view = render(<ReadModeFind body={BODY} bodyLoaded />);
    await waitFor(() => expect(screen.getByRole('status').textContent).toBe('2 of 2'));
    const mark = await waitFor(() => {
      const found = view.container.querySelector('mark.note-passage-landing');
      expect(found).not.toBeNull();
      return found!;
    });
    expect(Array.from(view.container.querySelectorAll('mark.note-passage-landing')).map((piece) => piece.textContent).join(''))
      .toBe('Checked the mounting angle again.');
    expect(mark.querySelector('.note-find-hit.active')?.textContent).toBe('mounting angle');

    fireEvent.click(screen.getByRole('button', { name: 'Find' }));
    await waitFor(() => expect(view.container.querySelector('mark.note-passage-landing')).toBeNull());
  });

  it('marks a passage whose quote is not on the page with Find left closed, until Find opens and closes', async () => {
    requestLanding({ ...SECOND_PASSAGE, quote: 'A sentence the page does not show.', passageLocation: passageLocationOf(BODY, SECOND_PASSAGE.quote) });
    const view = render(<ReadModeFind body={BODY} bodyLoaded />);
    await waitFor(() => expect(view.container.querySelector('mark.note-passage-landing')?.textContent).toBe(SECOND_PASSAGE.quote));
    expect(screen.queryByLabelText('Find in note')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Find' }));
    expect(view.container.querySelector('mark.note-passage-landing')).not.toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Find' }));
    await waitFor(() => expect(view.container.querySelector('mark.note-passage-landing')).toBeNull());
  });

  it('lands by the quote alone, unmarked, when the note changed since the search', async () => {
    const staleLocation = { ...passageLocationOf(BODY, SECOND_PASSAGE.quote), fingerprint: 1 };
    requestLanding({ ...SECOND_PASSAGE, passageLocation: staleLocation });
    const view = render(<ReadModeFind body={BODY} bodyLoaded />);
    await waitFor(() => expect(screen.getByRole('status').textContent).toBe('2 of 2'));
    expect(view.container.querySelector('mark.note-passage-landing')).toBeNull();
    expect(useToastStore.getState().queuedToasts).toEqual([]);
  });

  it('counts in the rendered text, so a link URL holding the pattern does not shift the match', async () => {
    requestLanding({ quote: 'Mounting angle was 30 degrees.', heading: 'Trial 17', excerpt: 'Mounting angle was 30 degrees.', findPattern: 'angle', passageLocation: null });
    const view = render(<ReadModeFind body={BODY_WITH_LINK} bodyLoaded />);
    await waitFor(() => expect(screen.getByRole('status').textContent).toBe('1 of 1'));
    expect(view.container.querySelector('.note-find-hit.active')?.parentElement?.textContent)
      .toBe('Mounting angle was 30 degrees.');
  });

  it('opens at the top with a notice when the quote is gone', async () => {
    requestLanding({ ...SECOND_PASSAGE, quote: 'A deleted sentence.' });
    render(<ReadModeFind body={BODY} bodyLoaded />);
    await waitFor(() => expect(useToastStore.getState().queuedToasts.map((toast) => toast.message))
      .toEqual([PASSAGE_NO_LONGER_IN_NOTE_MESSAGE]));
    expect(screen.queryByLabelText('Find in note')).toBeNull();
  });

  it('ignores and drops a request meant for another note', async () => {
    requestLanding(SECOND_PASSAGE, 'other');
    const view = render(<ReadModeFind body={BODY} bodyLoaded />);
    await waitFor(() => expect(view.container.querySelector('h2')).not.toBeNull());
    expect(screen.queryByLabelText('Find in note')).toBeNull();
    expect(useStore.getState().editorPassageLandingRequest).toBeNull();
  });

  it('focuses the input again when the reader reopens Find themselves', async () => {
    requestLanding(SECOND_PASSAGE);
    render(<ReadModeFind body={BODY} bodyLoaded />);
    await screen.findByLabelText('Find in note');
    fireEvent.click(screen.getByRole('button', { name: 'Find' }));
    fireEvent.click(screen.getByRole('button', { name: 'Find' }));
    expect(document.activeElement).toBe(screen.getByLabelText('Find in note'));
  });

  it('Cmd/Ctrl+F focuses a Find bar the landing left open and unfocused', async () => {
    requestLanding(SECOND_PASSAGE);
    render(<ReadModeFind body={BODY} bodyLoaded />);
    const input = await screen.findByLabelText('Find in note');
    expect(document.activeElement).not.toBe(input);
    act(() => {
      const apple = isApplePlatform();
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'f', metaKey: apple, ctrlKey: !apple, bubbles: true }));
    });
    expect(document.activeElement).toBe(input);
  });
});

describe('findMatchCountLabel', () => {
  it('reads "n of m", says when nothing matches, and is empty with no pattern', () => {
    expect(findMatchCountLabel('angle', 2, 0)).toBe('1 of 2');
    expect(findMatchCountLabel('angle', 0, 0)).toBe('No matches');
    expect(findMatchCountLabel('  ', 0, 0)).toBe('');
  });
});
