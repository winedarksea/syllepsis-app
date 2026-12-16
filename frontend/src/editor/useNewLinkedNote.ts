// "New linked note": a separate thought started from the middle of another note. Nothing typed may
// be lost on the way, so each step waits for the one before: this note is saved, the new note is
// made, its link goes in at the caret, this note is saved again, and only then does the new note
// open. A step that fails leaves the writer here with their text.

import { useCallback, useRef } from 'react';
import { captureCategoryOf, categoriesStillHiding } from '../lib/categoryCaptures';
import { createNoteAndOpenEditor } from '../lib/createNoteAndOpenEditor';
import { useStore } from '../lib/store';
import { showErrorToast, showToast } from '../lib/toastStore';
import type { NoteDto } from '../types';
import { NEW_LINKED_NOTE_LINK_TEXT, rememberNewLinkedNote } from './linkedNoteReturns';
import { hasLifecycleLock } from './lockedDraft';
import type { NoteLinkInsertionTarget } from './noteLinkInsertion';

const LINK_NOT_PLACED_MESSAGE = 'The new note was made, but its link could not be added here.';

/** Why a linked note cannot be started from `note`, or null when it can. */
export function newLinkedNoteDisabledReason(note: NoteDto): string | null {
  if (hasLifecycleLock(note)) return 'A locked note cannot take a new link';
  if (note.pin_locked) return 'The new note would not be PIN-locked. Make it from Notebox instead';
  return null;
}

/** The category the new note starts in (one the writer can remove there): one that hides this note
 * first, so a thought from a hidden note is not listed by accident; else the category this note was
 * started in; else its first. */
export function suggestedCategoryForLinkedNote(parent: NoteDto): string | undefined {
  const capturedIn = captureCategoryOf(parent.id);
  return categoriesStillHiding(parent)[0]
    ?? (capturedIn !== null && parent.categories.includes(capturedIn) ? capturedIn : parent.categories[0]);
}

export function useNewLinkedNote({ readNote, saveNote }: {
  /** The open note with its unsaved field edits. */
  readNote: () => NoteDto | null;
  /** Saves everything typed so far; false when it could not (the editor then shows why). */
  saveNote: () => Promise<boolean>;
}): (linkTarget: NoteLinkInsertionTarget) => Promise<void> {
  const inProgressRef = useRef(false);

  return useCallback(async (linkTarget) => {
    const parent = readNote();
    if (inProgressRef.current || !parent || newLinkedNoteDisabledReason(parent)) return;
    inProgressRef.current = true;
    try {
      if (!(await saveNote())) {
        linkTarget.restoreCaret();
        return;
      }
      await createNoteAndOpenEditor('note', {
        category: suggestedCategoryForLinkedNote(parent),
        linkedFromNoteId: parent.id,
        // Discarding it for being empty would leave the link pointing into Trash.
        keepWhenUntouched: true,
        beforeOpening: async (linkedNote) => {
          if (!linkTarget.insertNoteLink({ linkText: NEW_LINKED_NOTE_LINK_TEXT, noteId: linkedNote.id, separateFromWordBefore: true })) {
            showToast({
              kind: 'error',
              message: LINK_NOT_PLACED_MESSAGE,
              action: {
                label: 'Open', accessibleLabel: 'Open the new note',
                onAction: () => useStore.getState().openEditor(linkedNote.id, 'edit', { focusBody: 'end' }),
              },
            });
            return false;
          }
          rememberNewLinkedNote(parent.id, linkedNote.id);
          return saveNote();
        },
      });
    } catch (error) {
      showErrorToast(error, 'Could not start a linked note');
      linkTarget.restoreCaret();
    } finally {
      inProgressRef.current = false;
    }
  }, [readNote, saveNote]);
}
