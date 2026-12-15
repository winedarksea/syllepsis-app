// Question text being typed, kept while the app runs so leaving the view half-way (opening one of
// the notes from a peek, say) does not lose it. In memory only: a question is plain text that may
// quote its notes, so it is written to disk only when the writer saves it.

interface QuestionDraft {
  text: string;
  /** The notes the text may quote, so locking one can drop it. */
  noteIds: readonly string[];
}

const draftsByKey = new Map<string, QuestionDraft>();

/** One draft per pair of notes, whichever was picked first. */
export function newQuestionDraftKey(firstNoteId: string, secondNoteId: string): string {
  return `new:${[firstNoteId, secondNoteId].sort().join('|')}`;
}

export function questionEditDraftKey(questionId: string): string {
  return `edit:${questionId}`;
}

export function readQuestionDraft(key: string): string | null {
  return draftsByKey.get(key)?.text ?? null;
}

export function keepQuestionDraft(key: string, text: string, noteIds: readonly string[]): void {
  draftsByKey.set(key, { text, noteIds });
}

export function dropQuestionDraft(key: string): void {
  draftsByKey.delete(key);
}

/** A note was PIN-locked or deleted for good: text that may quote it must not outlive that. */
export function dropQuestionDraftsAboutNote(noteId: string): void {
  for (const [key, draft] of draftsByKey) {
    if (draft.noteIds.includes(noteId)) draftsByKey.delete(key);
  }
}
