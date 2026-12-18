// Marks a search passage in a rendered note: every text node piece inside the passage's range of
// the rendered text (renderedFindText) is wrapped in <mark class="note-passage-landing">. Per text
// node rather than per block element, because a passage can start or end mid-paragraph (a meaning
// passage is cut by length) and can span paragraphs, list items and table cells alike. Find hits
// are wrapped afterwards inside these marks, so both show.

import { collectRenderedTextNodes } from './renderedFindText';

export const PASSAGE_LANDING_MARK_CLASS = 'note-passage-landing';

/** Elements whose own text children are only the newlines between their blocks: a mark there
 * would be an inline box among blocks (and invalid in a table row), so those pieces stay bare. */
const BLOCK_CONTAINER_TAGS = new Set([
  'UL', 'OL', 'DL', 'TABLE', 'THEAD', 'TBODY', 'TFOOT', 'TR', 'BLOCKQUOTE', 'DIV', 'SECTION',
]);

/** A share of the viewport: a passage taller than this is not centred as a whole (its top would
 * be cut off), so the scroll goes to its find match instead. */
const PASSAGE_CENTERING_MAX_VIEWPORT_SHARE = 0.8;

function isBetweenBlocks(node: Text, root: HTMLElement): boolean {
  const parent = node.parentElement;
  return !node.data.trim() && (!parent || parent === root || BLOCK_CONTAINER_TAGS.has(parent.tagName));
}

/** Wraps `root`'s rendered text from `start` to `end` (indexes into the joined text nodes).
 * Returns the marks in document order. */
export function markRenderedPassage(root: HTMLElement, start: number, end: number): HTMLElement[] {
  const marks: HTMLElement[] = [];
  let nodeStart = 0;
  for (const node of collectRenderedTextNodes(root)) {
    const nodeEnd = nodeStart + node.data.length;
    const pieceStart = Math.max(start, nodeStart) - nodeStart;
    const pieceEnd = Math.min(end, nodeEnd) - nodeStart;
    nodeStart = nodeEnd;
    if (pieceStart >= pieceEnd || isBetweenBlocks(node, root) || !node.parentNode) continue;
    // Split off the text after, then the text before, leaving `node` as exactly the piece.
    if (pieceEnd < node.data.length) node.splitText(pieceEnd);
    const piece = pieceStart > 0 ? node.splitText(pieceStart) : node;
    const mark = root.ownerDocument.createElement('mark');
    mark.className = PASSAGE_LANDING_MARK_CLASS;
    piece.parentNode?.replaceChild(mark, piece);
    mark.append(piece);
    marks.push(mark);
  }
  return marks;
}

/** Scrolls a just-landed passage to the middle of the view, or its find match when the passage is
 * too tall to show whole. */
export function scrollPassageIntoView(marks: HTMLElement[], activeFindHit: HTMLElement | null) {
  if (marks.length === 0) return;
  const top = marks[0].getBoundingClientRect().top;
  const bottom = marks[marks.length - 1].getBoundingClientRect().bottom;
  const fitsInView = bottom - top <= window.innerHeight * PASSAGE_CENTERING_MAX_VIEWPORT_SHARE;
  const middle = (top + bottom) / 2;
  // The mark at the passage's vertical middle: centring it centres the passage.
  const middleMark = marks.find((mark) => mark.getBoundingClientRect().bottom >= middle) ?? marks[0];
  const target = fitsInView ? middleMark : activeFindHit ?? marks[0];
  target.scrollIntoView({ block: 'center', inline: 'nearest', behavior: 'smooth' });
}
