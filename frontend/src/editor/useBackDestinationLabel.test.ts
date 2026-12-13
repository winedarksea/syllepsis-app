import { describe, expect, it } from 'vitest';
import { BACK_LABEL_NOTE_TITLE_MAX_CHARS, backDestinationLabel } from './useBackDestinationLabel';

const categories = [{ name: 'garden', long_name: 'Kitchen Garden', heading_level: 1, hidden_in_lists: false }];

describe('backDestinationLabel', () => {
  it('names a category view by its long name', () => {
    expect(backDestinationLabel({ kind: 'view', view: 'category' }, 'garden', categories)).toBe('Back to Kitchen Garden');
    expect(backDestinationLabel({ kind: 'view', view: 'category' }, 'unknown', categories)).toBe('Back to unknown');
  });

  it('names the previous note, shortened, and an untitled one', () => {
    const longTitle = 'A'.repeat(BACK_LABEL_NOTE_TITLE_MAX_CHARS + 10);
    const label = backDestinationLabel({ kind: 'note', noteId: 'n', mode: 'read', title: longTitle, scrollOffsets: {} }, null, []);
    expect(label).toBe(`Back to “${'A'.repeat(BACK_LABEL_NOTE_TITLE_MAX_CHARS)}…”`);
    expect(backDestinationLabel({ kind: 'note', noteId: 'n', mode: 'read', title: '', scrollOffsets: {} }, null, []))
      .toBe('Back to “(untitled)”');
  });

  it('defaults to the Notebox with nothing recorded', () => {
    expect(backDestinationLabel(null, null, [])).toBe('Back to Notebox');
  });
});
