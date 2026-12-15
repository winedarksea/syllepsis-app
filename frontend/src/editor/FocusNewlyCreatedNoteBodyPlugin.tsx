// Puts the caret at the end (or start) of the body when the store asks for it (a note was just
// created), so the user can start typing at once. Mounted inside the Lexical composer, which exists only in
// edit mode once plugins have loaded; the request waits in the store until then.

import { useEffect, type RefObject } from 'react';
import { useLexicalComposerContext } from '@lexical/react/LexicalComposerContext';
import { useStore } from '../lib/store';

/** True when the user already moved focus somewhere in the editor (clicked the title while the
 * body was loading, or a header button): moving it would put their next keystrokes or key
 * presses somewhere they did not choose. */
function userAlreadyFocusedSomethingInEditor(editorContainer: HTMLElement | null, bodyRoot: HTMLElement): boolean {
  const focused = document.activeElement;
  return focused instanceof HTMLElement && focused !== bodyRoot && !!editorContainer?.contains(focused);
}

export function FocusNewlyCreatedNoteBodyPlugin({
  noteId,
  editorContainerRef,
}: {
  noteId: string;
  editorContainerRef: RefObject<HTMLElement | null>;
}) {
  const [editor] = useLexicalComposerContext();
  const focusRequest = useStore((state) => state.editorFocusBodyRequest);
  const consumeFocusRequest = useStore((state) => state.consumeEditorFocusBodyRequest);

  useEffect(() => {
    if (!focusRequest || focusRequest.noteId !== noteId) return;
    // Fires at once with the current root, or later when the content-editable mounts.
    return editor.registerRootListener((bodyRoot) => {
      if (!bodyRoot) return;
      if (!userAlreadyFocusedSomethingInEditor(editorContainerRef.current, bodyRoot)) {
        bodyRoot.focus({ preventScroll: true });
        editor.focus(undefined, { defaultSelection: focusRequest.caretAt === 'start' ? 'rootStart' : 'rootEnd' });
      }
      consumeFocusRequest(focusRequest.token);
    });
  }, [consumeFocusRequest, editor, editorContainerRef, focusRequest, noteId]);

  return null;
}
