// The note's outline for the editor rail: its ATX headings, read from the markdown so the outline
// follows typing without waiting for a render. Each entry carries the heading's slug under the
// shared rule (uniqueHeadingSlugs), which is how a click finds the heading on screen
// (findRenderedHeadingBySlug) and how heading links name it, so the three always agree.
//
// The text slugged is what the rendered heading shows: link destinations, images and HTML tags
// add no words on screen, so they are dropped here too. Markup characters (`*`, `_`, backticks)
// are left in: the slug rule treats them as separators, exactly as it treats their absence.
// Headings inside `%%comments%%` and code fences are not headings a reader sees, so they are
// skipped, as core's visible_heading_spans skips them.

import { uniqueHeadingSlugs } from '../../lib/noteLinks';

export interface NoteOutlineHeading {
  /** 1 for `#`, up to 6. */
  level: number;
  /** The heading as a reader sees it, markup markers removed. */
  text: string;
  /** Unique within the note (`trial-14`, a repeat `trial-14-2`). */
  slug: string;
}

const ATX_HEADING_LINE = /^ {0,3}(#{1,6})(?:[ \t]+(.*?))?[ \t]*$/;
/** An ATX heading's optional closing sequence: spaces then only `#`s. */
const ATX_CLOSING_SEQUENCE = /(?:^|[ \t]+)#+$/;
const FENCE_LINE = /^ {0,3}(`{3,}|~{3,})/;
const COMMENT_SPAN = /%%[\s\S]*?%%/g;
const IMAGE_MARKUP = /!\[[^\]]*\]\([^)]*\)/g;
const LINK_MARKUP = /\[([^\]]*)\]\([^)]*\)/g;
const HTML_TAG = /<\/?[A-Za-z][^>]*>/g;
/** Emphasis and code markers, dropped from the shown text only (underscores stay: snake_case). */
const DISPLAY_MARKUP_MARKERS = /\*+|`+/g;

/** The text a rendered heading shows for the raw heading content. */
function visibleHeadingText(rawHeadingContent: string): string {
  return rawHeadingContent
    .replace(ATX_CLOSING_SEQUENCE, '')
    .replace(IMAGE_MARKUP, '')
    .replace(LINK_MARKUP, '$1')
    .replace(HTML_TAG, '')
    .trim();
}

interface RawHeading {
  level: number;
  visibleText: string;
}

function rawHeadingsOutsideFences(markdownWithoutComments: string): RawHeading[] {
  const headings: RawHeading[] = [];
  let openFence: { character: string; length: number } | null = null;
  for (const line of markdownWithoutComments.split(/\r?\n/)) {
    const fence = FENCE_LINE.exec(line);
    if (openFence) {
      if (fence && fence[1][0] === openFence.character && fence[1].length >= openFence.length
        && line.trim() === fence[1]) {
        openFence = null;
      }
      continue;
    }
    if (fence) {
      openFence = { character: fence[1][0], length: fence[1].length };
      continue;
    }
    const heading = ATX_HEADING_LINE.exec(line);
    if (heading) headings.push({ level: heading[1].length, visibleText: visibleHeadingText(heading[2] ?? '') });
  }
  return headings;
}

/** The note's headings in document order, with their unique slugs. */
export function noteOutlineHeadings(markdown: string): NoteOutlineHeading[] {
  const headings = rawHeadingsOutsideFences(markdown.replace(COMMENT_SPAN, ''));
  const slugs = uniqueHeadingSlugs(headings.map((heading) => heading.visibleText));
  return headings.map((heading, index) => ({
    level: heading.level,
    text: heading.visibleText.replace(DISPLAY_MARKUP_MARKERS, '').replace(/\s+/g, ' ').trim(),
    slug: slugs[index],
  }));
}
