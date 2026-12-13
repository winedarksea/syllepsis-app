// The note's outline for the editor rail: its headings, read from the markdown so the outline
// follows typing without waiting for a render. They are the headings CommonMark sees (setext, and
// inside quotes and list items too), as core's visible_heading_spans and the Read view see them,
// so each entry's slug under the shared rule (uniqueHeadingSlugs) is the one a heading link uses
// and the one findRenderedHeadingBySlug finds on screen. Headings overlapping a `%%comment%%` are
// skipped, as core skips them: the reader never sees them.
//
// Edit mode turns only top-level `#` lines into heading elements, so its on-screen headings are a
// subset: each entry also carries its slug among that subset (or null), so a jump in Edit mode
// lands on the same heading.

import { uniqueHeadingSlugs } from '../../lib/noteLinks';
import type { Token, Tokens } from 'marked';
import { childTokens, lexNoteMarkdown, visibleInlineText } from './railMarkdownTokens';

export interface NoteOutlineHeading {
  /** 1 for `#`, up to 6. */
  level: number;
  /** The heading as a reader sees it, markup markers removed. */
  text: string;
  /** Unique within the note (`trial-14`, a repeat `trial-14-2`). */
  slug: string;
  /** Its slug among the headings Edit mode shows as headings; null when Edit mode shows it as text. */
  editModeSlug: string | null;
}

/** A `%%comment%%` span, as core's dialect matches it: shortest, across lines. */
const COMMENT_SPAN = /%%[\s\S]*?%%/g;
/** The line shape Edit mode's markdown import makes a heading from (no indent, space after). */
const EDIT_MODE_HEADING_LINE = /^#{1,6}[ \t]/;

interface LocatedHeading {
  token: Tokens.Heading;
  /** Where the heading sits in the lexed text, for the comment-overlap check. */
  start: number;
  end: number;
  shownAsHeadingInEditMode: boolean;
}

function nestedHeadings(token: Token): Tokens.Heading[] {
  return childTokens(token).flatMap((child) => (child.type === 'heading' ? [child as Tokens.Heading] : nestedHeadings(child)));
}

/** Every heading with its range in `lexedText`. A nested heading's raw has its container's markers
 * (`> `, list indent) stripped, so its range is found by searching its first line inside the
 * container; failing that, the whole container stands in. */
function locatedHeadings(blockTokens: readonly Token[], lexedText: string): LocatedHeading[] {
  const located: LocatedHeading[] = [];
  let blockStart = 0;
  for (const block of blockTokens) {
    const blockEnd = blockStart + block.raw.length;
    if (block.type === 'heading') {
      located.push({
        token: block as Tokens.Heading, start: blockStart, end: blockEnd,
        shownAsHeadingInEditMode: EDIT_MODE_HEADING_LINE.test(block.raw),
      });
    } else {
      let searchFrom = blockStart;
      for (const heading of nestedHeadings(block)) {
        const firstLine = heading.raw.split('\n')[0].trim();
        const foundAt = lexedText.indexOf(firstLine, searchFrom);
        const insideBlock = foundAt !== -1 && foundAt + firstLine.length <= blockEnd;
        if (insideBlock) searchFrom = foundAt + firstLine.length;
        located.push({
          token: heading,
          start: insideBlock ? foundAt : blockStart,
          end: insideBlock ? foundAt + firstLine.length : blockEnd,
          shownAsHeadingInEditMode: false,
        });
      }
    }
    blockStart = blockEnd;
  }
  return located;
}

/** The note's headings in document order, with their unique slugs. */
export function noteOutlineHeadings(markdown: string): NoteOutlineHeading[] {
  const blockTokens = lexNoteMarkdown(markdown);
  const lexedText = blockTokens.map((token) => token.raw).join('');
  const commentRanges = Array.from(lexedText.matchAll(COMMENT_SPAN), (match) => ({
    start: match.index, end: match.index + match[0].length,
  }));
  const visibleHeadings = locatedHeadings(blockTokens, lexedText).filter(({ start, end }) => (
    !commentRanges.some((comment) => comment.start < end && start < comment.end)
  ));
  const texts = visibleHeadings.map(({ token }) => visibleInlineText(token.tokens));
  const slugs = uniqueHeadingSlugs(texts);
  const editModeIndexes = visibleHeadings.flatMap((heading, index) => (heading.shownAsHeadingInEditMode ? [index] : []));
  const editModeSlugs = uniqueHeadingSlugs(editModeIndexes.map((index) => texts[index]));
  const editModeSlugByIndex = new Map(editModeIndexes.map((headingIndex, editModeIndex) => [headingIndex, editModeSlugs[editModeIndex]]));
  return visibleHeadings.map(({ token }, index) => ({
    level: token.depth,
    text: texts[index].replace(/\s+/g, ' ').trim(),
    slug: slugs[index],
    editModeSlug: editModeSlugByIndex.get(index) ?? null,
  }));
}
