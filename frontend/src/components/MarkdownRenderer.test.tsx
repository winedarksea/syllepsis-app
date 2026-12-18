import { cleanup, render, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { MarkdownRenderer } from './MarkdownRenderer';

const mocks = vi.hoisted(() => ({
  renderNoteMarkdown: vi.fn(async ({ markdown }: { markdown?: string | null }) => `<p>${markdown ?? ''}</p>`),
}));

vi.mock('../lib/api', () => ({
  api: {
    renderNoteMarkdown: mocks.renderNoteMarkdown,
  },
}));

vi.mock('@tauri-apps/plugin-opener', () => ({
  openUrl: vi.fn(),
}));

describe('MarkdownRenderer find highlighting', () => {
  beforeEach(() => {
    cleanup();
    vi.clearAllMocks();
    Element.prototype.scrollIntoView = vi.fn();
    mocks.renderNoteMarkdown.mockImplementation(async ({ markdown }: { markdown?: string | null }) => `<p>${markdown ?? ''}</p>`);
  });

  it('highlights literal case-insensitive matches in rendered text', async () => {
    const onMatchCount = vi.fn();

    const { container } = render(
      <MarkdownRenderer
        markdown="Alpha beta ALPHA"
        findPattern="alpha"
        findMatchIndex={1}
        onMatchCount={onMatchCount}
      />,
    );

    await waitFor(() => {
      expect(container.querySelectorAll('mark.note-find-hit')).toHaveLength(2);
    });
    expect(container.querySelector('mark.active')?.textContent).toBe('ALPHA');
    expect(onMatchCount).toHaveBeenLastCalledWith(2);
  });

  it('treats regex characters as literal text', async () => {
    const { container } = render(
      <MarkdownRenderer markdown="a.b axb" findPattern="a.b" findMatchIndex={0} />,
    );

    await waitFor(() => {
      expect(container.querySelectorAll('mark.note-find-hit')).toHaveLength(1);
    });
    expect(container.querySelector('mark')?.textContent).toBe('a.b');
  });

  it('highlights a match that spans multiple text nodes across inline markup', async () => {
    // Text nodes after parsing: "al", "pha", " beta alpha" — concatenated: "alpha beta alpha".
    // Two logical matches: the first split across the "al"/"pha" node boundary (<em> inserts a
    // node break mid-word), the second entirely inside the trailing text node.
    mocks.renderNoteMarkdown.mockResolvedValueOnce('<p>al<em>pha</em> beta alpha</p>');
    const onMatchCount = vi.fn();

    const { container } = render(
      <MarkdownRenderer markdown="al*pha* beta alpha" findPattern="alpha" findMatchIndex={0} onMatchCount={onMatchCount} />,
    );

    await waitFor(() => {
      expect(container.querySelectorAll('mark.note-find-hit')).toHaveLength(3);
    });
    const marks = container.querySelectorAll('mark.note-find-hit');
    expect(marks[0].textContent).toBe('al');
    expect(marks[1].textContent).toBe('pha');
    expect(marks[2].textContent).toBe('alpha');
    // findMatchIndex={0} selects the first logical match (split across marks[0] and marks[1]).
    expect(marks[0].classList.contains('active')).toBe(true);
    expect(marks[1].classList.contains('active')).toBe(true);
    expect(marks[2].classList.contains('active')).toBe(false);
    expect(onMatchCount).toHaveBeenLastCalledWith(2);
  });
});

describe('MarkdownRenderer search passage mark', () => {
  const MARKDOWN = 'passage markdown';
  const HTML = '<p>Lead.</p>\n<p>The <em>pump</em> failed.</p>\n<ul>\n<li>Two</li>\n<li>One</li>\n</ul>\n<p>Tail.</p>';
  // The text nodes joined, the newlines between blocks included.
  const RENDERED_TEXT = 'Lead.\nThe pump failed.\n\nTwo\nOne\n\nTail.';
  const PASSAGE_START = RENDERED_TEXT.indexOf('The pump');
  const PASSAGE_END = RENDERED_TEXT.indexOf('One') + 'One'.length;

  beforeEach(() => {
    cleanup();
    Element.prototype.scrollIntoView = vi.fn();
    mocks.renderNoteMarkdown.mockImplementation(async () => HTML);
  });

  it('marks the passage across inline markup and blocks, leaving the newlines between blocks bare', async () => {
    const highlight = { markdown: MARKDOWN, start: PASSAGE_START, end: PASSAGE_END };
    const { container } = render(<MarkdownRenderer markdown={MARKDOWN} passageHighlight={highlight} />);
    await waitFor(() => expect(container.querySelectorAll('mark.note-passage-landing').length).toBeGreaterThan(0));
    const marked = Array.from(container.querySelectorAll('mark.note-passage-landing')).map((mark) => mark.textContent);
    expect(marked).toEqual(['The ', 'pump', ' failed.', 'Two', 'One']);
    expect(container.querySelector('ul > mark')).toBeNull();
    expect(container.textContent).toBe(RENDERED_TEXT);
  });

  it('nests find hits inside the mark and scrolls to the passage once, then to the active match', async () => {
    const highlight = { markdown: MARKDOWN, start: PASSAGE_START, end: PASSAGE_END };
    const view = render(<MarkdownRenderer markdown={MARKDOWN} passageHighlight={highlight} findPattern="o" findMatchIndex={0} />);
    const container = () => view.container;
    await waitFor(() => expect(container().querySelector('mark.note-passage-landing mark.note-find-hit')).not.toBeNull());
    const scrolled = vi.mocked(Element.prototype.scrollIntoView).mock.contexts as Element[];
    expect(scrolled.at(-1)?.classList.contains('note-passage-landing')).toBe(true);

    view.rerender(<MarkdownRenderer markdown={MARKDOWN} passageHighlight={highlight} findPattern="o" findMatchIndex={1} />);
    await waitFor(() => expect(scrolled.at(-1)?.classList.contains('active')).toBe(true));
    expect(container().querySelector('mark.note-passage-landing')).not.toBeNull();
  });

  it('marks nothing for a passage located in other markdown', async () => {
    const highlight = { markdown: 'older markdown', start: PASSAGE_START, end: PASSAGE_END };
    const { container } = render(<MarkdownRenderer markdown={MARKDOWN} passageHighlight={highlight} />);
    await waitFor(() => expect(container.querySelector('p')).not.toBeNull());
    expect(container.querySelector('mark.note-passage-landing')).toBeNull();
  });
});
