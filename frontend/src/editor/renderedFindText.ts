// The text Read-mode Find searches: every text node of the rendered note, joined in document
// order. MarkdownRenderer highlights matches in exactly this text, so counts and match indexes
// taken from it agree with what is highlighted (link URLs, %%comments%% and markup are not in it).

/** A rendered heading, by where its text starts in `RenderedFindText.text`. */
export interface RenderedHeading {
  start: number;
  /** The heading as shown, whitespace collapsed. */
  text: string;
}

export interface RenderedFindText {
  /** The markdown this was rendered from: a render still in flight for older markdown is stale. */
  markdown: string;
  text: string;
  /** In reading order; tells a repeated passage apart by the section it sits in. */
  headings: RenderedHeading[];
}

const HEADING_ELEMENTS_SELECTOR = 'h1, h2, h3, h4, h5, h6';

export function collapseWhitespace(text: string): string {
  return text.replace(/\s+/g, ' ').trim();
}

/** Non-empty text nodes under `root`, in document order. */
export function collectRenderedTextNodes(root: HTMLElement): Text[] {
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
    acceptNode: (node) => node.textContent ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_REJECT,
  });
  const nodes: Text[] = [];
  let node = walker.nextNode();
  while (node) {
    nodes.push(node as Text);
    node = walker.nextNode();
  }
  return nodes;
}

export function readRenderedFindText(root: HTMLElement, markdown: string): RenderedFindText {
  const headings: RenderedHeading[] = [];
  let text = '';
  let currentHeading: Element | null = null;
  for (const node of collectRenderedTextNodes(root)) {
    const heading = node.parentElement?.closest(HEADING_ELEMENTS_SELECTOR) ?? null;
    if (heading && heading !== currentHeading && root.contains(heading)) {
      headings.push({ start: text.length, text: collapseWhitespace(heading.textContent ?? '') });
    }
    currentHeading = heading;
    text += node.data;
  }
  return { markdown, text, headings };
}
