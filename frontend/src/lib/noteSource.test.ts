import { describe, expect, it } from 'vitest';
import type { SourceOrigin } from '../types';
import {
  citableNoteSourceOf, sourceBadgeLabel, sourceCitationText,
  sourceKindLabel, sourcePageLabel,
} from './noteSource';

const CHEN: SourceOrigin = { source_id: '01jf3k6w0000000000000000cd', title: 'Chen et al.', kind: 'pdf', page_start: 12, page_end: 12 };

describe('source labels', () => {
  it('builds the badge from title, kind and pages', () => {
    expect(sourceBadgeLabel(CHEN)).toBe('Chen et al. · PDF · p. 12');
    expect(sourceBadgeLabel({ ...CHEN, page_end: 13 })).toBe('Chen et al. · PDF · pp. 12–13');
    expect(sourceBadgeLabel({ source_id: 'x', title: 'Talk notes' })).toBe('Talk notes');
  });

  it('labels pages from either end and never a backwards range', () => {
    expect(sourcePageLabel({})).toBeNull();
    expect(sourcePageLabel({ page_start: null, page_end: 4 })).toBe('p. 4');
    expect(sourcePageLabel({ page_start: 7, page_end: 3 })).toBe('p. 7');
  });

  it('keeps an unknown kind readable and names an untitled source', () => {
    expect(sourceKindLabel('podcast')).toBe('podcast');
    expect(sourceKindLabel('  ')).toBeNull();
    expect(sourceBadgeLabel({ source_id: 'x', title: ' ', kind: 'web' })).toBe('Untitled source · Web page');
  });

  it('writes a citation as title and pages', () => {
    expect(sourceCitationText({ ...CHEN, page_end: 13 })).toBe('Chen et al., pp. 12–13');
    expect(sourceCitationText({ source_id: 'x', title: 'Chen et al.' })).toBe('Chen et al.');
  });

  it('drops a tag mark from a cited title, which core would read as a category', () => {
    expect(sourceCitationText({ ...CHEN, title: 'Report #5 on C# and #tags' })).toBe('Report 5 on C# and tags, p. 12');
  });

  it('cites a source note unless it is PIN-locked, even while unlocked', () => {
    type Citable = Parameters<typeof citableNoteSourceOf>[0];
    const fromSource = { metadata: { origin: { source: CHEN } } } as Citable;
    expect(citableNoteSourceOf({ metadata: {} } as Citable)).toBeNull();
    expect(citableNoteSourceOf(fromSource)).toEqual(CHEN);
    expect(citableNoteSourceOf({ ...fromSource, pin_locked: true })).toBeNull();
  });
});
