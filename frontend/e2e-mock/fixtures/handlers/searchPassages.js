// SearchHit.passages for the mock search, mirroring core's search/hit_passages.rs for literal
// matches: paragraphs holding query words (stopwords dropped), ranked by distinct words, then
// occurrences, then reading order; each with its nearest heading, an excerpt around the first
// occurrence, and a quote (that occurrence's sentence) copied verbatim from the body. The mock
// has no vectors, so it never returns meaning passages. Rendering is approximated: each list item
// is its own block, excerpts drop emphasis and code marks, and a sentence holding markup is not
// quoted (core never quotes across markup), so the quote falls back to the matched word.
// heading_slug uses the shared rule (uniqueHeadingSlugs) counted over the note's headings.
// passage_range covers the block's source text (core stops short of closing markup; the mock does
// not), with core's fingerprint, so Read marks the passage as it does against core.
import { uniqueHeadingSlugs } from '../../../src/lib/noteLinks.ts';
import { passageFingerprint } from '../../../src/lib/passageFingerprint.ts';

const utf8Encoder = new TextEncoder();

// Core's search.max_passages_per_hit default.
const MAX_PASSAGES_PER_HIT = 2;
// Same window as core's search/snippet.rs.
const EXCERPT_CHARS = 200;
const EXCERPT_LEAD_CHARS = 40;

// Core's search/stopwords.rs list.
const SEARCH_STOPWORDS = new Set(('a about after all also am an and any are as at be because been before being between both '
  + 'but by can could did do does doing during each few for from further had has have having he her here hers herself '
  + 'him himself his how i if in into is it its itself just me more most my myself of on once only or other our ours '
  + 'ourselves own same she should so some such than that the their theirs them themselves then there these they this '
  + 'those through to too until very was we were what when where which while who whom why will with would you your '
  + 'yours yourself yourselves').split(' '));

const HEADING_LINE = /^ {0,3}#{1,6}[ \t]+(.*?)(?:[ \t]+#+)?[ \t]*$/;
const LIST_ITEM_MARKER = /^\s*(?:[-*+]|\d+[.)])\s+/;
const INLINE_MARKUP = /[*_`]/g;

function contentTerms(query) {
  const terms = query.toLowerCase().split(/[^\p{L}\p{N}]+/u).filter((term) => term && !SEARCH_STOPWORDS.has(term));
  return [...new Set(terms)].sort();
}

/** Paragraph blocks in reading order with the heading (and its slug) above each, and where each
 * block's text starts in the body. */
function paragraphBlocks(body) {
  const paragraphs = body.split(/\n\s*\n/).map((paragraph) => paragraph.trim()).filter(Boolean);
  const headingSlugs = uniqueHeadingSlugs(paragraphs.map((text) => HEADING_LINE.exec(text)?.[1]).filter((text) => text !== undefined));
  const blocks = [];
  let heading = null;
  let headingSlug = null;
  let headingIndex = -1;
  let cursor = 0;
  for (const text of paragraphs) {
    const headingMatch = HEADING_LINE.exec(text);
    if (headingMatch) {
      headingIndex += 1;
      heading = headingMatch[1];
      headingSlug = headingSlugs[headingIndex];
    }
    const lines = text.split('\n');
    const isList = lines.every((line) => LIST_ITEM_MARKER.test(line));
    const blockTexts = headingMatch ? [headingMatch[1]] : isList ? lines.map((line) => line.replace(LIST_ITEM_MARKER, '')) : [text];
    for (const blockText of blockTexts) {
      const start = body.indexOf(blockText, cursor);
      cursor = start + blockText.length;
      blocks.push({ text: blockText, heading, headingSlug, start });
    }
  }
  return blocks;
}

function termOccurrences(text, terms) {
  const lowerText = text.toLowerCase();
  const occurrences = [];
  terms.forEach((term, termIndex) => {
    for (let start = lowerText.indexOf(term); start >= 0; start = lowerText.indexOf(term, start + term.length)) {
      occurrences.push({ start, end: start + term.length, termIndex });
    }
  });
  return occurrences.sort((left, right) => left.start - right.start);
}

/** The sentence around `start`: ends at . ! ? followed by whitespace or the end, as in core. */
function sentenceAround(text, start, end) {
  let sentenceStart = 0;
  for (let index = 0; index < start; index += 1) {
    if (/[.!?]/.test(text[index]) && /\s/.test(text[index + 1] ?? '')) sentenceStart = index + 1;
  }
  let sentenceEnd = text.length;
  for (let index = end; index < text.length; index += 1) {
    if (/[.!?]/.test(text[index]) && (index + 1 === text.length || /\s/.test(text[index + 1]))) {
      sentenceEnd = index + 1;
      break;
    }
  }
  return text.slice(sentenceStart, sentenceEnd).trim();
}

function excerptAround(text, start) {
  const excerptStart = Math.max(0, start - EXCERPT_LEAD_CHARS);
  const excerptEnd = Math.min(text.length, excerptStart + EXCERPT_CHARS);
  return (excerptStart > 0 ? '…' : '') + text.slice(excerptStart, excerptEnd) + (excerptEnd < text.length ? '…' : '');
}

export function literalPassages(body, query) {
  const terms = contentTerms(query);
  if (terms.length === 0) return [];
  return paragraphBlocks(body)
    .map((block, readingOrder) => {
      const occurrences = termOccurrences(block.text, terms);
      const distinctTerms = new Set(occurrences.map((occurrence) => occurrence.termIndex)).size;
      return { block, occurrences, distinctTerms, readingOrder };
    })
    .filter((candidate) => candidate.occurrences.length > 0)
    .sort((left, right) => right.distinctTerms - left.distinctTerms
      || right.occurrences.length - left.occurrences.length
      || left.readingOrder - right.readingOrder)
    .map(({ block, occurrences }) => {
      const first = occurrences[0];
      const sentence = sentenceAround(block.text, first.start, first.end);
      const quote = /[*_`[\]]/.test(sentence) ? block.text.slice(first.start, first.end) : sentence;
      const excerpt = excerptAround(block.text, first.start).replace(INLINE_MARKUP, '');
      const byteStart = utf8Encoder.encode(body.slice(0, block.start)).length;
      return {
        heading: block.heading, heading_slug: block.headingSlug, excerpt, quote, match_kind: 'literal',
        passage_range: { byte_start: byteStart, byte_end: byteStart + utf8Encoder.encode(block.text).length },
        passage_fingerprint: passageFingerprint(block.text),
      };
    })
    .filter((passage) => body.includes(passage.quote))
    .slice(0, MAX_PASSAGES_PER_HIT);
}
