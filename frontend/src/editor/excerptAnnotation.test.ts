import { describe, expect, it } from 'vitest';
import type { SourceOrigin } from '../types';
import { annotationStartingBody, excerptCitationMarkdown } from './excerptAnnotation';

const SOURCE: SourceOrigin = { source_id: 's', title: 'The ` key [2nd ed.]', kind: 'pdf', page_start: 3 };

describe('an excerpt\'s citation', () => {
  it('escapes what would break the link in a source title, copied or starting a note', () => {
    const citation = '[The \\` key \\[2nd ed.\\], p. 3](syllepsis://note/n1)';
    expect(excerptCitationMarkdown({ id: 'n1' }, SOURCE)).toBe(citation);
    expect(annotationStartingBody({ id: 'n1' }, SOURCE)).toBe(`On ${citation}: `);
  });
});
