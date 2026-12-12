// Editor timing constants: how long typing may pause before the editor converts or saves it.

/** Autosave waits this long after the last edit. The unmount and blur flushes cover the gap. */
export const AUTOSAVE_DELAY_AFTER_LAST_EDIT_MS = 1500;

/** Markdown export of the Lexical body is coalesced to one per pause this long, not per keystroke.
 * Saves flush it immediately, so the delay never makes a save stale. */
export const BODY_MARKDOWN_COALESCE_DELAY_MS = 250;
