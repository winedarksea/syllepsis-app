// Note links on drawing elements: Excalidraw's `link` field holds `syllepsis://note/<id>`, and the
// drawing note's body carries a "linked notes" list of the same targets as titled markdown links,
// so search, backlinks and Read mode see them. All building and parsing goes through
// lib/noteLinks, the one place the link shape is defined.

import type { ExcalidrawElement } from '@excalidraw/excalidraw/element/types';
import { buildNoteLinkUrl, noteLinkMarkdown, parseNoteLinkUrl } from '../lib/noteLinks';

type WithLink = { link?: string | null };

/** Marks the start of the generated list; everything after it is rewritten on each sync. */
const LINKED_NOTES_SECTION_PATTERN = /\n\n<!-- linked notes -->[\s\S]*$/;
const LINKED_NOTES_SECTION_MARKER = '<!-- linked notes -->';
// A markdown link destination in the body, bare or in `<…>`.
const MARKDOWN_LINK_DESTINATION_PATTERN = /\]\(<?([^\s()<>]+)>?\)/g;

/** The element's link URL, when it has one. */
export function elementLink(element: ExcalidrawElement): string | null {
  return (element as ExcalidrawElement & WithLink).link ?? null;
}

/** The note id an element links to (heading slug dropped), or null. */
export function linkedNoteIdOfElement(element: ExcalidrawElement): string | null {
  const link = elementLink(element);
  return link ? parseNoteLinkUrl(link)?.noteRef ?? null : null;
}

/** The URL an element gets when linked to `noteId`. */
export function drawingElementNoteLink(noteId: string): string {
  return buildNoteLinkUrl(noteId);
}

/** Ids of the notes the elements link to. */
export function noteLinksFromElements(elements: readonly ExcalidrawElement[]): Set<string> {
  const ids = new Set<string>();
  for (const element of elements) {
    const noteId = linkedNoteIdOfElement(element);
    if (noteId) ids.add(noteId);
  }
  return ids;
}

/** Ids of the notes linked from a markdown body. */
export function parseLinkedNoteIds(body: string): Set<string> {
  const ids = new Set<string>();
  for (const match of body.matchAll(MARKDOWN_LINK_DESTINATION_PATTERN)) {
    const noteId = parseNoteLinkUrl(match[1])?.noteRef;
    if (noteId) ids.add(noteId);
  }
  return ids;
}

/** `body` without the generated linked-notes list. */
export function bodyWithoutNoteLinksSection(body: string): string {
  return body.replace(LINKED_NOTES_SECTION_PATTERN, '');
}

/** Strip then rebuild the linked-note section at the end of a markdown body. */
export function bodyWithNoteLinks(baseBody: string, noteIds: string[], titles: Record<string, string>): string {
  const clean = bodyWithoutNoteLinksSection(baseBody);
  if (noteIds.length === 0) return clean;
  const lines = noteIds.map((id) => `- ${noteLinkMarkdown(titles[id] ?? id, id)}`);
  return `${clean}\n\n${LINKED_NOTES_SECTION_MARKER}\n${lines.join('\n')}`;
}
