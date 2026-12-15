import { describe, expect, it } from 'vitest';
import { noteOutlineHeadings } from '../editor/rail/noteOutline';
import type { SearchHitPassage } from '../types';
import { passageLinkTargetFromHit, passageLinkTargetInNote, wholeNoteLinkExplanation } from './passageLinks';

function passage(heading: string | null, headingSlug: string | null): SearchHitPassage {
  return { heading, heading_slug: headingSlug, excerpt: 'mounting angle', quote: 'mounting angle', match_kind: 'literal' };
}

describe('passageLinkTargetInNote', () => {
  it('links a passage under a unique heading to its section', () => {
    expect(passageLinkTargetInNote(passage('Trial 17', 'trial-17'), noteOutlineHeadings('## Trial 14\n\n## Trial 17')))
      .toEqual({ kind: 'section', heading: 'Trial 17', headingSlug: 'trial-17' });
  });

  it.each([[null, null], ['  ', 'section']])('links a passage with heading %j to the note', (heading, slug) => {
    expect(passageLinkTargetFromHit(passage(heading, slug))).toMatchObject({ kind: 'note', reason: 'no-heading' });
  });

  const REPEATED = noteOutlineHeadings('## Setup\n\na\n\n## Run\n\n## Setup\n\nb');
  it('never links to either of two headings with the same text', () => {
    expect(REPEATED.map((heading) => heading.slug)).toEqual(['setup', 'run', 'setup-2']);
    expect(passageLinkTargetInNote(passage('Setup', 'setup'), REPEATED)).toMatchObject({ kind: 'note', reason: 'repeated-heading' });
    expect(passageLinkTargetInNote(passage('Setup', 'setup-2'), REPEATED)).toMatchObject({ kind: 'note', reason: 'repeated-heading' });
  });

  it('knows a numbered repeat from the hit alone, but not the first of the repeats', () => {
    expect(passageLinkTargetFromHit(passage('Setup', 'setup-2')).kind).toBe('note');
    expect(passageLinkTargetFromHit(passage('Setup', 'setup')).kind).toBe('section');
  });

  it('refuses a slug that a repeat of another heading also takes', () => {
    const headings = noteOutlineHeadings('## Setup\n\n## Setup 2\n\n## Setup');
    expect(headings.map((heading) => heading.slug)).toEqual(['setup', 'setup-2', 'setup-2']);
    expect(passageLinkTargetInNote(passage('Setup 2', 'setup-2'), headings)).toMatchObject({ kind: 'note', reason: 'repeated-heading' });
  });

  it('links to the note when the heading was renamed after the search', () => {
    const target = passageLinkTargetInNote(passage('Trial 17', 'trial-17'), noteOutlineHeadings('## Trial 17b'));
    expect(target).toMatchObject({ kind: 'note', reason: 'heading-gone' });
    expect(target.kind === 'note' && wholeNoteLinkExplanation(target)).toContain('“Trial 17” is no longer a heading');
  });
});
