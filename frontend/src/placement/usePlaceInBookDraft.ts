// The writer's unconfirmed choice in the dialog. Pure client state: changing it only changes
// which read-only preview is requested, never the book.

import { useMemo, useState } from 'react';
import type { NoteDto, PriorKind } from '../types';
import type { PlacementSuggestions, PlacementTarget } from '../types/placement';
import { DEFAULT_PLACEMENT_JOIN, type PlacementKind } from './placementDialogConfig';

export interface PlaceInBookDraft {
  kind: PlacementKind;
  afterNoteId: string | null;
  join: PriorKind;
  category: string | null;
  /** The "Also add category" checkbox; only sent when a suggested category is offered. */
  addSuggestedCategory: boolean;
}

export interface PlaceInBookDraftControls {
  draft: PlaceInBookDraft;
  setKind: (kind: PlacementKind) => void;
  chooseAfterNote: (noteId: string) => void;
  setJoin: (join: PriorKind) => void;
  chooseCategory: (category: string | null) => void;
  setAddSuggestedCategory: (add: boolean) => void;
}

/** Stored draft: `chosenCategory` undefined = the writer has not picked a heading yet, so the
 * suggested one applies as soon as the category list (which may load after the dialog) has it. */
type StoredDraft = Omit<PlaceInBookDraft, 'category'> & { chosenCategory: string | null | undefined };

function initialStoredDraft(suggestion: PlacementSuggestions | undefined): StoredDraft {
  return {
    kind: 'after_note',
    afterNoteId: suggestion?.anchors[0]?.note_id ?? null,
    join: DEFAULT_PLACEMENT_JOIN,
    chosenCategory: undefined,
    addSuggestedCategory: Boolean(suggestion?.category),
  };
}

export function usePlaceInBookDraft(
  suggestion: PlacementSuggestions | undefined,
  availableCategoryNames: readonly string[],
): PlaceInBookDraftControls {
  const [storedDraft, setStoredDraft] = useState(() => initialStoredDraft(suggestion));
  const suggestedCategory = suggestion?.category?.name ?? null;
  const suggestedCategoryAvailable = suggestedCategory !== null && availableCategoryNames.includes(suggestedCategory);
  return useMemo(() => {
    const { chosenCategory, ...rest } = storedDraft;
    const category = chosenCategory !== undefined ? chosenCategory : suggestedCategoryAvailable ? suggestedCategory : null;
    return {
      draft: { ...rest, category },
      setKind: (kind) => setStoredDraft((current) => ({ ...current, kind })),
      chooseAfterNote: (afterNoteId) => setStoredDraft((current) => ({ ...current, afterNoteId })),
      setJoin: (join) => setStoredDraft((current) => ({ ...current, join })),
      chooseCategory: (category) => setStoredDraft((current) => ({ ...current, chosenCategory: category })),
      setAddSuggestedCategory: (addSuggestedCategory) => setStoredDraft((current) => ({ ...current, addSuggestedCategory })),
    };
  }, [storedDraft, suggestedCategory, suggestedCategoryAvailable]);
}

/** The target the draft describes, or null while it is incomplete (no note / heading chosen). */
export function placementTargetOfDraft(draft: PlaceInBookDraft): PlacementTarget | null {
  if (draft.kind === 'after_note') {
    return draft.afterNoteId ? { kind: 'after_note', after_id: draft.afterNoteId, join: draft.join } : null;
  }
  return draft.category ? { kind: 'under_category', category: draft.category } : null;
}

/** The suggested category the checkbox offers: none when nothing was suggested or the note
 * already carries it. */
export function offeredSuggestedCategory(
  suggestion: PlacementSuggestions | undefined,
  note: NoteDto | null,
): string | null {
  const name = suggestion?.category?.name;
  if (!name || !note || note.categories.includes(name)) return null;
  return name;
}

export function addCategoryOfDraft(draft: PlaceInBookDraft, offeredCategory: string | null): string | null {
  return offeredCategory && draft.addSuggestedCategory ? offeredCategory : null;
}
