// "Compare with draft": what of the draft is compared with a found passage, and the two ways the
// passage can go into it. Captured when the lookup opens (as the link insertion caret is, see
// noteLinkInsertion.ts), because the lookup and its dialogs take focus from the body.
//
// The draft side, one rule for both modes: the writer's selection when there was one, otherwise
// the section holding the caret, from the nearest heading above it (included) to the next heading
// of the same or a higher level; above the first heading, from the top of the note. Edit mode
// reads it as the text it shows; Source mode as the markdown in the textarea.
//
// "Insert at the caret" puts the passage after the paragraph (block) holding the caret, never
// inside it: a passage is whole paragraphs, and splitting the writer's sentence around it would
// leave both halves to mend. "Replace" puts it exactly where the selected text was.
//
// Applying is one editor change (one Ctrl/Cmd+Z), made only while the captured place still holds
// what was previewed: a draft edited under it since is refused, never patched by a guess. The
// change reaches disk through the editor's normal autosave.

import { markdownSectionAround } from './draftSection';

/** Where the compared draft text sits in `sectionText` (UTF-16 indexes); a caret when equal. */
export interface DraftSpan {
  start: number;
  end: number;
}

export interface DraftSnapshot {
  /** What the writer had selected; '' for a caret. */
  selectedText: string;
  /** The section holding the caret, as the draft shows it. */
  sectionText: string;
  /** The selection or caret within `sectionText`, when it can be told exactly. */
  spanInSection: DraftSpan | null;
  /** Where in `sectionText` an inserted passage goes (the end of the caret's block), when known. */
  insertionPoint: number | null;
}

/** `undo` takes the change back when the draft is as the change left it; false (nothing done)
 * once the writer has edited since, when their own Ctrl/Cmd+Z history is the safe way back. */
export type DraftChangeOutcome = { applied: true; undo: () => boolean } | { applied: false };

export interface DraftPassageTarget {
  snapshot: DraftSnapshot;
  /** Adds `markdown` as blocks of its own after the block holding the captured caret (or the end
   * of the selection, which stays). */
  insertMarkdown: (markdown: string) => DraftChangeOutcome;
  /** Puts `markdown` in place of the captured selection. Refused without one. */
  replaceSelection: (markdown: string) => DraftChangeOutcome;
}

/** The text the draft side compares: the selection, else the section. */
export function comparedDraftText(snapshot: DraftSnapshot): string {
  return snapshot.selectedText || snapshot.sectionText;
}

const BLOCK_BREAK = '\n\n';

/** The end of the markdown block holding `index`: the next blank line, or the end of `text`. */
export function markdownBlockEnd(text: string, index: number): number {
  const blankLine = text.indexOf(BLOCK_BREAK, index);
  return blankLine < 0 ? text.length : blankLine;
}

/** `text` with the blank lines it needs to stand as its own blocks between `before` and `after`. */
export function asOwnBlocks(before: string, text: string, after: string): string {
  const leading = before === '' || before.endsWith(BLOCK_BREAK) ? '' : before.endsWith('\n') ? '\n' : BLOCK_BREAK;
  const trailing = after === '' || after.startsWith(BLOCK_BREAK) ? '' : after.startsWith('\n') ? '\n' : BLOCK_BREAK;
  return `${leading}${text}${trailing}`;
}

/** Types `text` over the textarea's `[start, end)` through the browser's editing command, so the
 * change handler (dirty marking, locked drafts) and the native undo stack see one ordinary edit. */
function typeOver(textarea: HTMLTextAreaElement, start: number, end: number, text: string): boolean {
  textarea.focus();
  textarea.setSelectionRange(start, end);
  return document.execCommand('insertText', false, text);
}

/** Source mode: the textarea's selection and the markdown section around it. */
export function captureTextareaDraftPassageTarget(textarea: HTMLTextAreaElement): DraftPassageTarget {
  const capturedValue = textarea.value;
  const capturedStart = textarea.selectionStart;
  const capturedEnd = textarea.selectionEnd;
  const section = markdownSectionAround(capturedValue, capturedStart);
  const sectionText = capturedValue.slice(section.start, section.end);
  const selectedText = capturedValue.slice(capturedStart, capturedEnd);
  // A selection reaching past the section (into the next one) has no place inside it.
  const spanInSection = capturedEnd <= section.end
    ? { start: capturedStart - section.start, end: capturedEnd - section.start }
    : null;

  const change = (start: number, end: number, text: string): DraftChangeOutcome => {
    if (!textarea.isConnected || textarea.readOnly || textarea.value !== capturedValue) return { applied: false };
    const replaced = capturedValue.slice(start, end);
    if (!typeOver(textarea, start, end, text)) return { applied: false };
    const valueAfter = textarea.value;
    return {
      applied: true,
      undo: () => {
        if (!textarea.isConnected || textarea.value !== valueAfter) return false;
        return typeOver(textarea, start, start + text.length, replaced);
      },
    };
  };

  // Bounded by the section, whose end is a block end too.
  const insertAt = Math.min(markdownBlockEnd(capturedValue, capturedEnd), section.end);
  return {
    snapshot: {
      selectedText, sectionText, spanInSection,
      insertionPoint: insertAt >= section.start ? insertAt - section.start : null,
    },
    insertMarkdown: (markdown) => change(insertAt, insertAt, asOwnBlocks(
      capturedValue.slice(0, insertAt), markdown, capturedValue.slice(insertAt),
    )),
    replaceSelection: (markdown) => (capturedStart === capturedEnd
      ? { applied: false }
      : change(capturedStart, capturedEnd, markdown)),
  };
}
