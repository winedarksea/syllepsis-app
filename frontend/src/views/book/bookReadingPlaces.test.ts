import { describe, expect, it } from 'vitest';
import type { PriorKind, RenderItem } from '../../types';
import { groupRenderItemsIntoBlocks } from './bookBlocks';
import { anchorInChangedBook, listBookPlaces, placeKeyOfNote } from './bookReadingPlaces';

function note(id: string, join: PriorKind = 'new_paragraph'): RenderItem {
  return {
    kind: 'note', id, title: id, summary: '', body: id, join,
    list_depth: 0, indented: false, numbered: false, pin_locked: false,
  };
}
const placesOf = (...items: RenderItem[]) => listBookPlaces(groupRenderItemsIntoBlocks(items).blocks);
const at = (noteId: string, offsetPx = 25) => ({ placeKey: placeKeyOfNote(noteId), offsetPx });

describe('book reading places', () => {
  it('keeps the anchor for a note that was renamed or joined to the one before', () => {
    const before = placesOf(note('a'), note('old-title-b'));
    const after = placesOf(note('a'), note('new-title-b', 'same_paragraph'));
    expect(anchorInChangedBook(at('old-title-b'), before, after)).toEqual(at('old-title-b'));
    expect(after.byKey.get(placeKeyOfNote('new-title-b')))
      .toEqual({ placeKey: placeKeyOfNote('b'), blockIndex: 0, noteIdWithinBlock: 'new-title-b' });
  });

  it('falls back to the nearest place left, preferring what followed', () => {
    const before = placesOf(note('a'), note('b'), note('c'), note('d'));
    expect(anchorInChangedBook(at('b'), before, placesOf(note('a'), note('c'), note('d')))).toEqual(at('c', 0));
    expect(anchorInChangedBook(at('b'), before, placesOf(note('a'), note('d')))).toEqual(at('a', 0));
    expect(anchorInChangedBook(at('b'), before, placesOf(note('z')))).toBeNull();
  });
});
