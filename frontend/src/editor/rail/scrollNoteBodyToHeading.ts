// Scrolling the note to an outline heading: the heading is found on screen by its slug
// (findRenderedHeadingBySlug), the same lookup a heading link uses.

import { findRenderedHeadingBySlug } from '../../lib/noteHeadingJump';
import { showToast } from '../../lib/toastStore';
import type { NoteScreenMode } from '../../types';
import type { NoteOutlineHeading } from './noteOutline';

const READ_MODE_BODY_SELECTOR = '.editor-read-body';
const EDIT_MODE_BODY_SELECTOR = '.lexical-content-editable';

const OUTLINE_HEADING_NOT_ON_SCREEN_NOTICE = 'That heading is not on screen yet. Try again in a moment.';
const OUTLINE_HEADING_READ_MODE_ONLY_NOTICE = 'Edit mode shows that heading as text. Switch to Read to jump to it.';

export type OutlineJumpOutcome = 'scrolled' | 'not-on-screen' | 'read-mode-only';

/** Scrolls the note body inside `editorContainer` to `outlineHeading`. */
export function scrollNoteBodyToHeading(
  editorContainer: HTMLElement,
  outlineHeading: Pick<NoteOutlineHeading, 'slug' | 'editModeSlug'>,
  mode: NoteScreenMode,
): OutlineJumpOutcome {
  const inEditMode = mode === 'edit';
  const slug = inEditMode ? outlineHeading.editModeSlug : outlineHeading.slug;
  if (slug === null) return 'read-mode-only';
  const body = editorContainer.querySelector<HTMLElement>(inEditMode ? EDIT_MODE_BODY_SELECTOR : READ_MODE_BODY_SELECTOR);
  // Edit mode still shows `%%comments%%` as text; the outline already skipped headings inside them.
  const heading = body ? findRenderedHeadingBySlug(body, slug, inEditMode) : null;
  if (!heading) return 'not-on-screen';
  heading.scrollIntoView({ block: 'start' });
  return 'scrolled';
}

/** The same, telling the reader when the heading could not be reached. */
export function jumpToOutlineHeading(
  editorContainer: HTMLElement | null, outlineHeading: NoteOutlineHeading, mode: NoteScreenMode,
): void {
  if (!editorContainer) return;
  const outcome = scrollNoteBodyToHeading(editorContainer, outlineHeading, mode);
  if (outcome === 'not-on-screen') showToast({ kind: 'info', message: OUTLINE_HEADING_NOT_ON_SCREEN_NOTICE });
  if (outcome === 'read-mode-only') showToast({ kind: 'info', message: OUTLINE_HEADING_READ_MODE_ONLY_NOTICE });
}
