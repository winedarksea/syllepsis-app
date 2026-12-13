import { describe, expect, it } from 'vitest';
import type { ExcalidrawElement } from '@excalidraw/excalidraw/element/types';
import { bodyWithNoteLinks, noteLinksFromElements, parseLinkedNoteIds } from './drawingNoteLinks';

const element = (link: string | null) => ({ id: `el-${link}`, link }) as unknown as ExcalidrawElement;

describe('drawing note links', () => {
  it('reads element links through the shared parser: a heading is not part of the id', () => {
    const ids = noteLinksFromElements([
      element('syllepsis://note/note-a#results'), element('https://example.com'), element(null), element('syllepsis://note/'),
    ]);
    expect([...ids]).toEqual(['note-a']);
  });

  it('writes titled links with escaped text and reads them back', () => {
    const body = bodyWithNoteLinks('Sketch.\n\n<!-- linked notes -->\n- [Old](syllepsis://note/gone)', ['note-a', 'note-b'], {
      'note-a': 'Plan [draft]',
    });
    expect(body).toBe(
      'Sketch.\n\n<!-- linked notes -->\n- [Plan \\[draft\\]](syllepsis://note/note-a)\n- [note-b](syllepsis://note/note-b)',
    );
    expect([...parseLinkedNoteIds(body)]).toEqual(['note-a', 'note-b']);
  });
});
