// Lands an opened note on the heading a followed link named (lib/noteHeadingJump). Runs once the
// note's body is on screen; a heading that is gone leaves the note at the top and says so, rather
// than scrolling somewhere near it.

import { useEffect, type RefObject } from 'react';
import {
  consumeNoteHeadingJump, findRenderedHeadingBySlug, missingHeadingNotice, useNoteHeadingJumpStore,
} from '../lib/noteHeadingJump';
import { showToast } from '../lib/toastStore';

/** Read mode's rendered body, or the rich-text editor's content (Edit mode). */
const NOTE_BODY_CONTENT_SELECTOR = '.editor-read-body, .lexical-content-editable';

/** Frames to wait for the body element itself: Edit mode mounts its editor a little after the note
 * reports visible (plugins still loading). Past this the jump is dropped as unanswerable. */
const MAX_FRAMES_AWAITING_NOTE_BODY = 30;

export function useNoteHeadingJump(
  noteId: string,
  bodyVisible: boolean,
  editorContainerRef: RefObject<HTMLElement | null>,
): void {
  const pendingJump = useNoteHeadingJumpStore((state) => state.pendingJump);

  useEffect(() => {
    if (!bodyVisible || !pendingJump || pendingJump.noteId !== noteId) return;
    let frameRequest = 0;
    let framesWaited = 0;
    const attemptJump = () => {
      const body = editorContainerRef.current?.querySelector<HTMLElement>(NOTE_BODY_CONTENT_SELECTOR);
      if (!body || !body.hasChildNodes()) {
        framesWaited += 1;
        if (framesWaited < MAX_FRAMES_AWAITING_NOTE_BODY) {
          frameRequest = requestAnimationFrame(attemptJump);
          return;
        }
        consumeNoteHeadingJump(pendingJump.token);
        return;
      }
      consumeNoteHeadingJump(pendingJump.token);
      const heading = findRenderedHeadingBySlug(body, pendingJump.headingSlug);
      // Instant: the note was just opened at this place, and a smooth scroll is cut short by the
      // layout still settling around a freshly opened note.
      if (heading) heading.scrollIntoView({ block: 'start' });
      else showToast({ kind: 'info', message: missingHeadingNotice(pendingJump.headingSlug) });
    };
    // A frame first: the body was just painted and Edit mode's content lands after a commit.
    frameRequest = requestAnimationFrame(attemptJump);
    return () => cancelAnimationFrame(frameRequest);
  }, [bodyVisible, editorContainerRef, noteId, pendingJump]);
}
