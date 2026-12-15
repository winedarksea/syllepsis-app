import { describe, expect, it } from 'vitest';
import { unlockedNote } from '../editor/editorTestFixtures';
import { patchSavedNotesIntoList } from './heldListViewStore';

const PREVIEW_CHARS = 12;

describe('patchSavedNotesIntoList', () => {
  it('counts the checklist of a saved note from its whole body before cutting it', () => {
    const saved = { ...unlockedNote(), body: '- [x] one\n- [x] two\n- [ ] three\n', checklist: null };
    const [patched] = patchSavedNotesIntoList([{ ...saved, body: '' }], [saved], PREVIEW_CHARS);
    expect(patched.body).toBe('- [x] one\n- ');
    expect(patched.body_is_preview).toBe(true);
    expect(patched.checklist).toEqual({ done: 2, total: 3, next_open_item: 'three' });
  });

  it('sends no checklist for a PIN-locked note', () => {
    const saved = { ...unlockedNote(), body: '- [ ] secret\n', pin_locked: true };
    expect(patchSavedNotesIntoList([saved], [saved], PREVIEW_CHARS)[0].checklist).toBeNull();
  });
});
