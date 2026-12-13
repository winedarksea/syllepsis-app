// Literal passages for mocked search hits, shaped like core's SearchHitPassage: paragraphs holding
// the query (whole phrase first, then any word), the nearest heading above, and that heading's
// slug by the shared rule (counted over the note's headings, as core counts visible ones).
import { uniqueHeadingSlugs } from '../../../src/lib/noteLinks.ts';

// Core's `search.max_passages_per_hit` default.
const MAX_PASSAGES_PER_HIT = 2;
const HEADING_LINE_PATTERN = /^#{1,6}\s+(.*?)\s*#*\s*$/;

function paragraphMatchStrength(paragraph, query) {
  const lowerParagraph = paragraph.toLowerCase();
  const phrase = query.trim().toLowerCase();
  if (phrase && lowerParagraph.includes(phrase)) return 2;
  const terms = phrase.split(/\s+/).filter(Boolean);
  return terms.some((term) => lowerParagraph.includes(term)) ? 1 : 0;
}

export function literalPassages(body, query) {
  const blocks = body.split(/\n\s*\n/).map((block) => block.trim()).filter(Boolean);
  const headingTexts = blocks
    .map((block) => HEADING_LINE_PATTERN.exec(block)?.[1])
    .filter((text) => text !== undefined);
  const headingSlugs = uniqueHeadingSlugs(headingTexts);
  let headingIndex = -1;
  const candidates = [];
  for (const block of blocks) {
    if (HEADING_LINE_PATTERN.test(block)) {
      headingIndex += 1;
      continue;
    }
    const strength = paragraphMatchStrength(block, query);
    if (strength === 0) continue;
    const text = block.replace(/\s+/g, ' ');
    candidates.push({
      strength,
      passage: {
        heading: headingIndex >= 0 ? headingTexts[headingIndex] : null,
        heading_slug: headingIndex >= 0 ? headingSlugs[headingIndex] : null,
        excerpt: text, quote: text, match_kind: 'literal',
      },
    });
  }
  // Stable sort: equal strength keeps reading order, as core does.
  return candidates
    .sort((left, right) => right.strength - left.strength)
    .slice(0, MAX_PASSAGES_PER_HIT)
    .map((candidate) => candidate.passage);
}
