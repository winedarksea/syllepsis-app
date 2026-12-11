import { render } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { BookBlockView } from './BookBlockView';

vi.mock('../../lib/api', () => ({
  api: { renderNoteMarkdown: vi.fn(async ({ markdown }: { markdown: string }) => `<p>${markdown}</p>`) },
}));
vi.mock('../../components/Icon', () => ({ Icon: () => null }));

describe('BookBlockView', () => {
  it('typesets a rendered note with the shared prose stylesheet', () => {
    const { container } = render(
      <BookBlockView
        block={{
          kind: 'paragraph',
          key: 'note-n1',
          notes: [{
            kind: 'note', id: 'n1', title: '', summary: '', body: 'A note body',
            join: 'new_paragraph', list_depth: 0, indented: false, numbered: false, pin_locked: false,
          }],
        }}
        onOpenNote={() => {}}
        onOpenCategory={() => {}}
      />,
    );

    expect(container.querySelector('.bv-rendered-note')?.classList.contains('prose')).toBe(true);
  });
});
