// The book's questions about two notes ("these disagree; settle it later"), read afresh by each
// view that shows them. Nothing is kept between views: a question is plain text that may quote its
// notes, and core withholds it the moment either note is hidden, locked or trashed.

import { useCallback, useEffect, useRef, useState } from 'react';
import { create } from 'zustand';
import { api } from '../../lib/api';
import { describeError, type DescribedError } from '../../lib/describeError';
import { useStore } from '../../lib/store';
import type { CreateOpenQuestionRequest, NoteDto, OpenQuestion } from '../../types';

/** Raised when the questions may have changed, so all mounted views read the list again. */
const useOpenQuestionsRevision = create<{ revision: number }>(() => ({ revision: 0 }));

/** Call after a write elsewhere that moves questions to another note (a merge). */
export function openQuestionsMayHaveChanged(): void {
  useOpenQuestionsRevision.setState(({ revision }) => ({ revision: revision + 1 }));
}

async function writeThenReread<Result>(write: Promise<Result>): Promise<Result> {
  const result = await write;
  openQuestionsMayHaveChanged();
  return result;
}

export const openQuestionWrites = {
  create: (request: CreateOpenQuestionRequest) => writeThenReread(api.createOpenQuestion(request)),
  updateText: (questionId: string, text: string) => writeThenReread(api.updateOpenQuestionText(questionId, text)),
  resolve: (questionId: string) => writeThenReread(api.resolveOpenQuestion(questionId)),
  reopen: (questionId: string) => writeThenReread(api.reopenOpenQuestion(questionId)),
  remove: (questionId: string) => writeThenReread(api.deleteOpenQuestion(questionId)),
};

export interface OpenQuestionsState {
  /** Open and resolved, newest first. */
  questions: OpenQuestion[];
  loaded: boolean;
  error: DescribedError | null;
}

const NOT_LOADED: OpenQuestionsState = { questions: [], loaded: false, error: null };

/** Reads on mount, after every question write, and whenever `revision` changes. */
export function useOpenQuestions(revision: unknown = null, enabled = true): OpenQuestionsState & { reload: () => void } {
  const writeRevision = useOpenQuestionsRevision((state) => state.revision);
  const bookPath = useStore((state) => state.book?.path ?? null);
  const [reloadCount, setReloadCount] = useState(0);
  const [state, setState] = useState<OpenQuestionsState & { bookPath: string | null }>({ ...NOT_LOADED, bookPath });
  const latestRequestIdRef = useRef(0);

  useEffect(() => {
    if (!enabled) return undefined;
    const requestId = latestRequestIdRef.current + 1;
    latestRequestIdRef.current = requestId;
    let cancelled = false;
    const isCurrent = () => !cancelled && requestId === latestRequestIdRef.current;
    void (async () => {
      try {
        const questions = await api.listOpenQuestions();
        if (isCurrent()) setState({ questions, loaded: true, error: null, bookPath });
      } catch (error) {
        if (isCurrent()) setState({ questions: [], loaded: true, error: describeError(error), bookPath });
      }
    })();
    return () => { cancelled = true; };
  }, [bookPath, enabled, reloadCount, revision, writeRevision]);

  const reload = useCallback(() => setReloadCount((count) => count + 1), []);
  // Another book's questions are never shown, not even until its own list arrives.
  return state.bookPath === bookPath ? { ...state, reload } : { ...NOT_LOADED, reload };
}

export function questionIsUnresolved(question: OpenQuestion): boolean {
  return !question.resolved_at;
}

/** Unresolved questions about exactly these two notes, whichever was asked about first. */
export function unresolvedQuestionsAboutPair(
  questions: readonly OpenQuestion[], firstNoteId: string, secondNoteId: string,
): OpenQuestion[] {
  return questions.filter((question) => questionIsUnresolved(question) && (
    (question.first.note_id === firstNoteId && question.second.note_id === secondNoteId)
    || (question.first.note_id === secondNoteId && question.second.note_id === firstNoteId)
  ));
}

/** Unresolved questions about a note of import `batchId`, among the notes in view. */
export function unresolvedQuestionCountForImport(
  questions: readonly OpenQuestion[], notes: readonly NoteDto[], batchId: string | null,
): number {
  if (batchId === null) return 0;
  const importedNoteIds = new Set(
    notes.filter((note) => note.metadata.origin?.import_batch?.id === batchId).map((note) => note.id),
  );
  return questions.filter((question) => questionIsUnresolved(question) && (
    importedNoteIds.has(question.first.note_id) || importedNoteIds.has(question.second.note_id)
  )).length;
}

export function unresolvedQuestionsText(count: number): string {
  return count === 1 ? '1 unresolved question' : `${count} unresolved questions`;
}
