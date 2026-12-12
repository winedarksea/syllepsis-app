// Puts the caret at the end of the body when the store asks for it (a note was just created), so
// the user can start typing at once. Mounted inside the Lexical composer, which exists only in
// edit mode once plugins have loaded; the request waits in the store until then.

import { useEffect, type RefObject } from 'react';
import { useLexicalComposerContext } from '@lexical/react/LexicalComposerContext';
import { useStore } from '../lib/store';

const TEXT_ENTRY_FIELD_SELECTOR = 'input, textarea, [contenteditable="true"]';

/** True when the user already put the caret in another editor field (e.g. clicked the title
 * while the body was loading): moving it would drop their next keystrokes in the wrong place. */
function anotherEditorFieldHasFocus(editorContainer: HTMLElement | null, bodyRoot: HTMLElement): boolean {
  const focused = document.activeElement;
  if (!(focused instanceof HTMLElement) || focused === bodyRoot || !editorContainer?.contains(focused)) return false;
  return focused.matches(TEXT_ENTRY_FIELD_SELECTOR) || focused.isContentEditable;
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
      if (!anotherEditorFieldHasFocus(editorContainerRef.current, bodyRoot)) {
        bodyRoot.focus({ preventScroll: true });
        editor.focus(undefined, { defaultSelection: 'rootEnd' });
      }
      consumeFocusRequest(focusRequest.token);
    });
  }, [consumeFocusRequest, editor, editorContainerRef, focusRequest, noteId]);

  return null;
}
