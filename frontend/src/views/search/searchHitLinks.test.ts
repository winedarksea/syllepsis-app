import { describe, expect, it } from 'vitest';
import { searchHit } from '../../test/searchHitFixture';
import { searchHitNoteLinkMarkdown, searchHitPassageLinkMarkdown } from './searchHitLinks';

const NOTE_ID = 'sound-journal-01jf0000';
const JOURNAL = searchHit(NOTE_ID, 'Sound localization journal', { first_line: 'Running log' });
const NOTE_LINK = `[Sound localization journal](syllepsis://note/${NOTE_ID})`;

describe('search hit links', () => {
  it('copies a titled link to the note, falling back to the first line for an untitled note', () => {
    expect(searchHitNoteLinkMarkdown(JOURNAL)).toBe(NOTE_LINK);
    expect(searchHitNoteLinkMarkdown({ ...JOURNAL, title: '' })).toBe(`[Running log](syllepsis://note/${NOTE_ID})`);
  });

  it('links a passage to its section, or to the note when the section cannot be named', () => {
    expect(searchHitPassageLinkMarkdown(JOURNAL, { kind: 'section', heading: 'Trial 17', headingSlug: 'trial-17' }))
      .toBe(`[Sound localization journal › Trial 17](syllepsis://note/${NOTE_ID}#trial-17)`);
    expect(searchHitPassageLinkMarkdown(JOURNAL, { kind: 'note', heading: null, reason: 'no-heading' })).toBe(NOTE_LINK);
  });

  it('escapes backticks in the title and the heading of a passage link', () => {
    expect(searchHitPassageLinkMarkdown({ ...JOURNAL, title: 'The ` key' }, { kind: 'section', heading: 'Using `x`', headingSlug: 'using-x' }))
      .toBe('[The \\` key › Using \\`x\\`]' + `(syllepsis://note/${NOTE_ID}#using-x)`);
  });

  it('keeps the title of a note locked since the search out of the link', () => {
    expect(searchHitPassageLinkMarkdown(JOURNAL, { kind: 'note', heading: null, reason: 'pin-locked' }))
      .toBe(`[Locked note](syllepsis://note/${NOTE_ID})`);
  });
});
