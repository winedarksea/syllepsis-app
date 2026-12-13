import { describe, expect, it } from 'vitest';
import type { SearchHit } from '../../types';
import { linkablePassageOf, searchHitNoteLinkMarkdown, searchHitPassageLinkMarkdown } from './searchHitLinks';

function hitWith(passages: SearchHit['passages'], title = 'Sound localization journal'): SearchHit {
  return { note_id: 'sound-journal-01jf0000', title, summary: '', first_line: 'Running log', passages } as unknown as SearchHit;
}

describe('search hit links', () => {
  it('copies a titled link to the note, falling back to the first line for an untitled note', () => {
    expect(searchHitNoteLinkMarkdown(hitWith([]))).toBe('[Sound localization journal](syllepsis://note/sound-journal-01jf0000)');
    expect(searchHitNoteLinkMarkdown(hitWith([], ''))).toBe('[Running log](syllepsis://note/sound-journal-01jf0000)');
  });

  it('links a passage to its heading slug, skipping passages above the first heading', () => {
    const hit = hitWith([
      { heading: null, heading_slug: null, excerpt: 'intro', quote: 'intro', match_kind: 'literal' },
      { heading: 'Trial 17', heading_slug: 'trial-17', excerpt: 'mounting angle', quote: 'mounting angle', match_kind: 'literal' },
    ]);
    const passage = linkablePassageOf(hit);
    expect(passage?.heading).toBe('Trial 17');
    expect(searchHitPassageLinkMarkdown(hit, passage!)).toBe(
      '[Sound localization journal › Trial 17](syllepsis://note/sound-journal-01jf0000#trial-17)',
    );
    expect(linkablePassageOf(hitWith([]))).toBeNull();
  });
});
