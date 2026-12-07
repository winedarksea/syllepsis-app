// Typed wrappers for the placement commands (tauri commands/placement.rs).

import { invoke } from '@tauri-apps/api/core';
import type { NoteDto, PriorKind } from '../types';
import type { InsertNoteAfterResult, PlacementSuggestions } from '../types/placement';

export const placementApi = {
  /** One call per visible page: suggestions for each id, in request order. */
  placementSuggestions: (ids: string[]) =>
    invoke<PlacementSuggestions[]>('placement_suggestions', { ids }),
  /** Writes the note from disk: save any unsaved editor text first. `anchorFromSuggestion`: the
   * server refuses the anchor if it became hidden, locked or excluded since it was suggested. */
  insertNoteAfter: (id: string, afterId: string, kind: PriorKind, anchorFromSuggestion: boolean) =>
    invoke<InsertNoteAfterResult>('insert_note_after', { id, afterId, kind, anchorFromSuggestion }),
  /** Tags the stored note; nothing else about it changes. */
  addNoteCategory: (id: string, category: string) =>
    invoke<NoteDto>('add_note_category', { id, category }),
};
