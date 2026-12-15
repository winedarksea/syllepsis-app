// State behind writing a question about two compared notes: the text (kept as a draft if the view
// goes away), the section of each note it points to, and saving it. Saving writes only the
// question; neither note nor the book order changes.

import { useMemo, useState } from 'react';
import { describeError, type DescribedError } from '../../lib/describeError';
import { showToast } from '../../lib/toastStore';
import type { NoteDto } from '../../types';
import type { ComparedNotes } from '../duplicates/comparedNotes';
import { showOpenQuestions } from './duplicateReviewTab';
import { dropQuestionDraft, keepQuestionDraft, newQuestionDraftKey, readQuestionDraft } from './questionDrafts';
import { linkableSections, sectionOfFirstMatch, type QuestionSection } from './questionSections';
import { openQuestionWrites } from './useOpenQuestions';

/** Core's limit for a question (app/open_questions.rs). */
export const QUESTION_TEXT_MAX_CHARS = 4000;

export const DISCARD_QUESTION_MESSAGE = 'Discard the question you were writing?';

/** Why no question can be saved about this note, or null. Core refuses the same notes: the saved
 * question is plain text, and one about a withheld note would give it away. */
function questionBlockedByNote(note: NoteDto): string | null {
  if (note.pin_locked) return 'A question cannot be saved about a PIN-locked note, because the question itself is not encrypted.';
  const { hidden, archived, exclude_from_search: excludedFromSearch } = note.metadata.lifecycle ?? {};
  if (hidden || archived || excludedFromSearch || Boolean(note.hidden_by_categories?.length)) {
    return 'A question can be saved only while both notes are visible in search.';
  }
  return null;
}

export interface QuestionSectionChoice {
  note: NoteDto;
  sections: QuestionSection[];
  /** '' points to the whole note. */
  chosenSlug: string;
  choose: (slug: string) => void;
}

export interface QuestionForReview {
  text: string;
  setText: (text: string) => void;
  sectionChoices: QuestionSectionChoice[];
  blockedReason: string | null;
  canSave: boolean;
  saving: boolean;
  error: DescribedError | null;
  hasUnsavedText: boolean;
  /** Resolves true once saved. */
  save: () => Promise<boolean>;
  discard: () => void;
}

const NO_SECTIONS: QuestionSection[] = [];

/** `compared` is null while the notes load; everything is inert until then. */
export function useQuestionForReview(compared: ComparedNotes | null): QuestionForReview {
  const firstNoteId = compared?.first.note.id ?? null;
  const secondNoteId = compared?.second.note.id ?? null;
  const draftKey = firstNoteId && secondNoteId ? newQuestionDraftKey(firstNoteId, secondNoteId) : null;

  // Tied to the pair, so a host that moves to another pair starts from that pair's own draft.
  const [typed, setTyped] = useState<{ draftKey: string; text: string } | null>(null);
  const text = draftKey === null ? '' : typed?.draftKey === draftKey ? typed.text : readQuestionDraft(draftKey) ?? '';
  const [chosenSlugs, setChosenSlugs] = useState<Record<string, string>>({});
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<DescribedError | null>(null);

  const suggestions = useMemo(() => {
    if (!compared) return null;
    const suggestFor = (side: ComparedNotes['first']) => {
      const sections = linkableSections(side);
      return { sections, slug: sectionOfFirstMatch(side, sections) ?? '' };
    };
    return { first: suggestFor(compared.first), second: suggestFor(compared.second) };
  }, [compared]);

  const setText = (nextText: string) => {
    if (draftKey === null || firstNoteId === null || secondNoteId === null) return;
    setTyped({ draftKey, text: nextText });
    if (nextText.trim()) keepQuestionDraft(draftKey, nextText, [firstNoteId, secondNoteId]);
    else dropQuestionDraft(draftKey);
  };
  const discard = () => setText('');

  const sectionChoices: QuestionSectionChoice[] = compared
    ? ([['first', compared.first.note], ['second', compared.second.note]] as const).map(([side, note]) => ({
      note,
      sections: suggestions?.[side].sections ?? NO_SECTIONS,
      chosenSlug: chosenSlugs[note.id] ?? suggestions?.[side].slug ?? '',
      choose: (slug: string) => setChosenSlugs((current) => ({ ...current, [note.id]: slug })),
    }))
    : [];
  const blockedReason = compared
    ? questionBlockedByNote(compared.first.note) ?? questionBlockedByNote(compared.second.note)
    : null;
  const canSave = compared !== null && blockedReason === null && text.trim() !== '' && !saving;

  const save = async (): Promise<boolean> => {
    if (!canSave) return false;
    setSaving(true);
    setError(null);
    try {
      const [first, second] = sectionChoices.map(({ note, chosenSlug }) => ({
        note_id: note.id, heading_slug: chosenSlug || null,
      }));
      await openQuestionWrites.create({ first, second, text });
      discard();
      showToast({
        kind: 'success',
        message: 'Flagged for review',
        action: { label: 'See questions', onAction: showOpenQuestions },
      });
      return true;
    } catch (saveError) {
      setError(describeError(saveError));
      return false;
    } finally {
      setSaving(false);
    }
  };

  return {
    text, setText, sectionChoices, blockedReason, canSave, saving, error,
    hasUnsavedText: text.trim() !== '', save, discard,
  };
}
