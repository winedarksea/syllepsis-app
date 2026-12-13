// Scrolling the note to an outline heading: the heading is found on screen by its slug
// (findRenderedHeadingBySlug), the same lookup a heading link uses.

import { findRenderedHeadingBySlug } from '../../lib/noteHeadingJump';
import type { NoteScreenMode } from '../../types';

const READ_MODE_BODY_SELECTOR = '.editor-read-body';
const EDIT_MODE_BODY_SELECTOR = '.lexical-content-editable';

export const OUTLINE_HEADING_NOT_ON_SCREEN_NOTICE = 'That heading is not on screen yet. Try again in a moment.';

/** Scrolls the note body inside `editorContainer` to the heading with `slug`; false if not found. */
export function scrollNoteBodyToHeading(editorContainer: HTMLElement, slug: string, mode: NoteScreenMode): boolean {
  const bodySelector = mode === 'read' ? READ_MODE_BODY_SELECTOR : EDIT_MODE_BODY_SELECTOR;
  const body = editorContainer.querySelector<HTMLElement>(bodySelector);
  // Edit mode still shows `%%comments%%` as text; the outline already skipped headings inside them.
  const heading = body ? findRenderedHeadingBySlug(body, slug, mode === 'edit') : null;
  heading?.scrollIntoView({ block: 'start' });
  return heading !== null;
}
