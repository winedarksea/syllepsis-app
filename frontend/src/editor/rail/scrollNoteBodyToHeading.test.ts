import { describe, expect, it, vi } from 'vitest';
import { noteOutlineHeadings } from './noteOutline';
import { scrollNoteBodyToHeading } from './scrollNoteBodyToHeading';

// Read mode renders the setext heading as an h2; Edit mode shows it as a paragraph and a rule.
const BODY = 'Trial 1\n---\n\n## Trial 1\n';

function editorContainerWith(bodyHtml: string): { container: HTMLElement; headings: HTMLElement[] } {
  const container = document.createElement('div');
  container.innerHTML = bodyHtml;
  const headings = Array.from(container.querySelectorAll<HTMLElement>('h2'));
  for (const heading of headings) heading.scrollIntoView = vi.fn();
  return { container, headings };
}

describe('scrollNoteBodyToHeading', () => {
  it('lands on the clicked heading in Read mode, past a setext heading of the same text', () => {
    const { container, headings } = editorContainerWith('<div class="editor-read-body"><h2>Trial 1</h2><h2>Trial 1</h2></div>');
    const [, atxHeading] = noteOutlineHeadings(BODY);
    expect(scrollNoteBodyToHeading(container, atxHeading, 'read')).toBe('scrolled');
    expect(headings[1].scrollIntoView).toHaveBeenCalled();
    expect(headings[0].scrollIntoView).not.toHaveBeenCalled();
  });

  it('uses Edit mode slugs there, and says when Edit mode shows the heading as text', () => {
    const { container, headings } = editorContainerWith('<div class="lexical-content-editable"><p>Trial 1</p><hr><h2>Trial 1</h2></div>');
    const [setextHeading, atxHeading] = noteOutlineHeadings(BODY);
    expect(scrollNoteBodyToHeading(container, atxHeading, 'edit')).toBe('scrolled');
    expect(headings[0].scrollIntoView).toHaveBeenCalled();
    expect(scrollNoteBodyToHeading(container, setextHeading, 'edit')).toBe('read-mode-only');
  });

  it('reports a heading that is not rendered yet', () => {
    const { container } = editorContainerWith('<div class="editor-read-body"></div>');
    expect(scrollNoteBodyToHeading(container, noteOutlineHeadings(BODY)[0], 'read')).toBe('not-on-screen');
  });
});
