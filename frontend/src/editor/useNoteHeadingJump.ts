// Lands an opened note on the heading a followed link named (lib/noteHeadingJump). Runs once the
// note's body is on screen; a heading that is gone leaves the note at the top and says so, rather
// than scrolling somewhere near it. A note that cannot show headings where it opened (Source
// mode, a drawing, table or picture, a locked placeholder) also says so: the jump never fails
// silently.

import { useEffect, type RefObject } from 'react';
import {
  consumeNoteHeadingJump, findRenderedHeadingBySlug, headingJumpUnavailableNotice, missingHeadingNotice,
  useNoteHeadingJumpStore,
} from '../lib/noteHeadingJump';
import { showToast } from '../lib/toastStore';
import type { NoteDto, NoteScreenMode } from '../types';

const READ_MODE_BODY_CLASS = 'editor-read-body';
const EDIT_MODE_BODY_CLASS = 'lexical-content-editable';
const NOTE_BODY_CONTENT_SELECTOR = `.${READ_MODE_BODY_CLASS}, .${EDIT_MODE_BODY_CLASS}`;

export const NOTE_HEADING_JUMP_CONFIG = {
  /** How long to wait for the body element itself: Edit mode mounts its editor after the note
   * reports visible (plugins still loading), which takes a while on a slow phone. Past this the
   * jump is given up and the reader told. */
  maximumNoteBodyWaitMilliseconds: 3000,
} as const;

/** Note types whose body is prose with headings (the others are a grid, an image or a sketch). */
const PROSE_NOTE_TYPES: ReadonlySet<NoteDto['type']> = new Set(['note', 'commentary']);

/** Whether `note` shows its headings as heading elements in `mode`. */
export function noteShowsHeadings(note: NoteDto, mode: NoteScreenMode): boolean {
  return mode !== 'source' && PROSE_NOTE_TYPES.has(note.type) && !(note.pin_locked && !note.unlocked);
}

export interface NoteHeadingJumpHost {
  noteId: string;
  note: NoteDto | null;
  mode: NoteScreenMode;
  bodyVisible: boolean;
  editorContainerRef: RefObject<HTMLElement | null>;
}

export function useNoteHeadingJump({ noteId, note, mode, bodyVisible, editorContainerRef }: NoteHeadingJumpHost): void {
  const pendingJump = useNoteHeadingJumpStore((state) => state.pendingJump);

  useEffect(() => {
    if (!bodyVisible || !note || !pendingJump || pendingJump.noteId !== noteId) return;
    const notifyUnavailable = () => {
      consumeNoteHeadingJump(pendingJump.token);
      showToast({ kind: 'info', message: headingJumpUnavailableNotice(pendingJump.headingSlug) });
    };
    if (!noteShowsHeadings(note, mode)) {
      notifyUnavailable();
      return;
    }
    let frameRequest = 0;
    const waitStartedAt = performance.now();
    const attemptJump = () => {
      const body = editorContainerRef.current?.querySelector<HTMLElement>(NOTE_BODY_CONTENT_SELECTOR);
      if (!body || !body.hasChildNodes()) {
        if (performance.now() - waitStartedAt < NOTE_HEADING_JUMP_CONFIG.maximumNoteBodyWaitMilliseconds) {
          frameRequest = requestAnimationFrame(attemptJump);
        } else {
          notifyUnavailable();
        }
        return;
      }
      consumeNoteHeadingJump(pendingJump.token);
      const commentsShownAsText = body.classList.contains(EDIT_MODE_BODY_CLASS);
      const heading = findRenderedHeadingBySlug(body, pendingJump.headingSlug, commentsShownAsText);
      // Instant: the note was just opened at this place, and a smooth scroll is cut short by the
      // layout still settling around a freshly opened note.
      if (heading) heading.scrollIntoView({ block: 'start' });
      else showToast({ kind: 'info', message: missingHeadingNotice(pendingJump.headingSlug) });
    };
    // A frame first: the body was just painted and Edit mode's content lands after a commit.
    frameRequest = requestAnimationFrame(attemptJump);
    return () => cancelAnimationFrame(frameRequest);
  }, [bodyVisible, editorContainerRef, mode, note, noteId, pendingJump]);
}
