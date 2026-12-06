import { describe, expect, it } from 'vitest';
import { storedNoteDiffersFromBaselines } from './externalNoteChange';
import { unlockedNote } from './editorTestFixtures';

describe('storedNoteDiffersFromBaselines', () => {
  const baseline = unlockedNote({ body: 'stored body' });

  it('ignores line-ending differences and unchanged content', () => {
    expect(storedNoteDiffersFromBaselines({ ...baseline, body: 'stored body' }, [baseline])).toBe(false);
    const crlf = unlockedNote({ body: 'a\r\nb' });
    expect(storedNoteDiffersFromBaselines({ ...crlf, body: 'a\nb' }, [crlf])).toBe(false);
  });

  it('does not flag a save that landed between the event and the reply', () => {
    const saved = { ...baseline, body: 'just saved' };
    expect(storedNoteDiffersFromBaselines(saved, [baseline, saved])).toBe(false);
  });

  it('flags a real change to the body, title, summary or categories', () => {
    expect(storedNoteDiffersFromBaselines({ ...baseline, body: 'pulled' }, [baseline])).toBe(true);
    expect(storedNoteDiffersFromBaselines({ ...baseline, title: 'Renamed' }, [baseline])).toBe(true);
    expect(storedNoteDiffersFromBaselines({ ...baseline, categories: ['x'] }, [baseline])).toBe(true);
  });

  it('never flags without a baseline', () => {
    expect(storedNoteDiffersFromBaselines(baseline, [null])).toBe(false);
  });
});
