// Source mode's ⌘/Ctrl+K: the same note lookup as Edit mode, inserting the link's markdown at the
// textarea's caret (noteLinkInsertion's textarea target), and comparing a passage with the draft
// around that caret (draftPassageTarget's textarea target).

import type { RefObject } from 'react';
import { APP_SHORTCUTS, useAppShortcut } from '../lib/appShortcuts';
import { captureTextareaDraftPassageTarget } from './draftPassageTarget';
import { captureTextareaLinkInsertionTarget } from './noteLinkInsertion';
import { useQuickLookupLauncher } from './QuickLookupLauncher';

export function SourceModeNoteLinkLookup({ noteId, textareaRef, canRewriteDraft }: {
  noteId: string;
  textareaRef: RefObject<HTMLTextAreaElement | null>;
  /** False for a PIN- or lifecycle-locked draft, which "Compare with draft" must not rewrite. */
  canRewriteDraft: boolean;
}) {
  const { openQuickLookup, quickLookupElement } = useQuickLookupLauncher(noteId);

  useAppShortcut({
    ...APP_SHORTCUTS.openSearch,
    id: 'link-to-note-source',
    label: 'Link to a note',
    handler: () => {
      const textarea = textareaRef.current;
      if (!textarea) return;
      const writable = !textarea.readOnly;
      openQuickLookup(
        writable ? captureTextareaLinkInsertionTarget(textarea) : null,
        writable && canRewriteDraft ? captureTextareaDraftPassageTarget(textarea) : null,
      );
    },
    when: (event) => event.target !== null && event.target === textareaRef.current,
  });

  return quickLookupElement;
}
