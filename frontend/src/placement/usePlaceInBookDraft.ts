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

function initialDraft(suggestion: PlacementSuggestions | undefined, availableCategoryNames: readonly string[]): PlaceInBookDraft {
  const suggestedCategory = suggestion?.category?.name ?? null;
  return {
    kind: 'after_note',
    afterNoteId: suggestion?.anchors[0]?.note_id ?? null,
    join: DEFAULT_PLACEMENT_JOIN,
    category: suggestedCategory && availableCategoryNames.includes(suggestedCategory) ? suggestedCategory : null,
    addSuggestedCategory: suggestedCategory !== null,
  };
}

export function usePlaceInBookDraft(
  suggestion: PlacementSuggestions | undefined,
  availableCategoryNames: readonly string[],
): PlaceInBookDraftControls {
  const [draft, setDraft] = useState(() => initialDraft(suggestion, availableCategoryNames));
  return useMemo(() => ({
    draft,
    setKind: (kind) => setDraft((current) => ({ ...current, kind })),
    chooseAfterNote: (afterNoteId) => setDraft((current) => ({ ...current, afterNoteId })),
    setJoin: (join) => setDraft((current) => ({ ...current, join })),
    chooseCategory: (category) => setDraft((current) => ({ ...current, category })),
    setAddSuggestedCategory: (addSuggestedCategory) => setDraft((current) => ({ ...current, addSuggestedCategory })),
  }), [draft]);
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
