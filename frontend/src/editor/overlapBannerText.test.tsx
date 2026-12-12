import { describe, expect, it } from 'vitest';
import { bookPositionLabel, overlapBannerLine, paragraphSpanForPassage } from './overlapBannerText';
import type { OverlapCandidate, PassageMatch } from '../types';

const utf8 = new TextEncoder();

/** A match whose query range covers `passage`, found in `body` by string search. */
function matchFor(body: string, passage: string): PassageMatch {
  const characterIndex = body.indexOf(passage);
  const byteStart = utf8.encode(body.slice(0, characterIndex)).length;
  const byteEnd = byteStart + utf8.encode(passage).length;
  return {
    ranges: [{ byte_start: byteStart, byte_end: byteEnd }, { byte_start: 0, byte_end: 1 }],
    query_text: passage,
    similarity: 0.97,
  };
}

function candidate(overrides: Partial<OverlapCandidate>): OverlapCandidate {
  return {
    note_id: 'c1',
    title: 'Kitchen draft',
    score: 0.6,
    direction: 'query_in_candidate',
    semantic_containment: 0.6,
    lexical_containment: 0.4,
    centroid_similarity: 0.7,
    matches: [],
    query_position: null,
    candidate_position: { chapter_path: ['Ch. 2', 'Kitchen'], ordinal: 4 },
    ...overrides,
  };
}

const BODY = 'First paragraph.\n\nSecond — café paragraph.\n\n  \nThird paragraph.\n\nFourth one.';

describe('paragraphSpanForPassage', () => {
  it('maps UTF-8 byte ranges after multi-byte characters to the right paragraph', () => {
    const match = matchFor(BODY, 'Third paragraph.');
    expect(paragraphSpanForPassage(BODY, match.ranges[0], match.query_text)).toEqual([3, 3]);
  });

  it('reports a passage spanning merged paragraphs as a range', () => {
    const passage = 'Second — café paragraph.\n\n  \nThird paragraph.';
    const match = matchFor(BODY, passage);
    expect(paragraphSpanForPassage(BODY, match.ranges[0], passage)).toEqual([2, 3]);
  });

  it('keeps a leading byte-order mark in the offset arithmetic', () => {
    const bodyWithBom = `\uFEFF${BODY}`;
    // A one-character shift would start this passage inside the separator, in paragraph 1.
    const match = matchFor(bodyWithBom, 'Second — café paragraph.');
    expect(paragraphSpanForPassage(bodyWithBom, match.ranges[0], match.query_text)).toEqual([2, 2]);
  });

  it('returns null when the body changed under the range', () => {
    const match = matchFor(BODY, 'Third paragraph.');
    const edited = `Inserted.\n\n${BODY}`;
    expect(paragraphSpanForPassage(edited, match.ranges[0], match.query_text)).toBeNull();
  });
});

describe('overlapBannerLine', () => {
  it('names the paragraph and the chapter path of the note it appears in', () => {
    const line = overlapBannerLine(candidate({ matches: [matchFor(BODY, 'Third paragraph.')] }), BODY);
    expect(line).toEqual({ before: 'Paragraph 3 appears in ', after: ' (Ch. 2 › Kitchen)' });
  });

  it('merges adjacent paragraphs into runs', () => {
    const matches = ['First paragraph.', 'Second — café paragraph.', 'Fourth one.'].map((text) => matchFor(BODY, text));
    expect(overlapBannerLine(candidate({ matches }), BODY).before).toBe('Paragraphs 1–2, 4 appear in ');
  });

  it('falls back to a paragraph-free sentence for lexical-only overlap', () => {
    expect(overlapBannerLine(candidate({}), BODY).before).toBe('Text from this note appears in ');
  });

  it('words the candidate-inside-this-note and mutual directions', () => {
    const inside = overlapBannerLine(
      candidate({ direction: 'candidate_in_query', matches: [matchFor(BODY, 'Fourth one.')] }),
      BODY,
    );
    expect(inside).toEqual({ before: '', after: ' (Ch. 2 › Kitchen) is repeated in paragraph 4 of this note' });
    expect(overlapBannerLine(candidate({ direction: 'mutual' }), BODY).before).toBe('Near-duplicate of ');
  });
});

describe('bookPositionLabel', () => {
  it('labels not-in-book and chapterless notes', () => {
    expect(bookPositionLabel(null)).toBe('not in book');
    expect(bookPositionLabel({ chapter_path: [], ordinal: 0 })).toBe('no chapter');
  });
});
