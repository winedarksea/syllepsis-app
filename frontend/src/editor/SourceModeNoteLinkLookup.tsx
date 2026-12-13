// Source mode's ⌘/Ctrl+K: the same note lookup as Edit mode, inserting the link's markdown at the
// textarea's caret (noteLinkInsertion's textarea target).

import type { RefObject } from 'react';
import { APP_SHORTCUTS, useAppShortcut } from '../lib/appShortcuts';
import { captureTextareaLinkInsertionTarget } from './noteLinkInsertion';
import { useQuickLookupLauncher } from './QuickLookupLauncher';

export function SourceModeNoteLinkLookup({ noteId, textareaRef }: {
  noteId: string;
  textareaRef: RefObject<HTMLTextAreaElement | null>;
}) {
  const { openQuickLookup, quickLookupElement } = useQuickLookupLauncher(noteId);

  useAppShortcut({
    ...APP_SHORTCUTS.openSearch,
    id: 'link-to-note-source',
    label: 'Link to a note',
    handler: () => {
      const textarea = textareaRef.current;
      if (textarea) openQuickLookup(textarea.readOnly ? null : captureTextareaLinkInsertionTarget(textarea));
    },
    when: (event) => event.target !== null && event.target === textareaRef.current,
  });

  return quickLookupElement;
}
