// Typed wrappers for the placement commands (tauri commands/placement.rs).

import { invoke } from './ipcTiming';
import type { NoteDto, PriorKind } from '../types';
import type {
  InsertNoteAfterResult,
  NoteRemoval,
  NoteRemovalPreview,
  PlaceNoteResult,
  PlacementPreview,
  PlacementSuggestions,
  PlacementTarget,
  PlacementTargetNote,
  RemovalScope,
} from '../types/placement';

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
  /** The one write path of "Place in book". Writes the note from disk: save editor text first.
   * `addCategory` tags the note first; a refused category or target writes nothing. */
  placeNote: (id: string, target: PlacementTarget, addCategory: string | null) =>
    invoke<PlaceNoteResult>('place_note', { id, target, addCategory }),
  /** What `placeNote` with the same arguments would do; read-only. */
  previewNotePlacement: (id: string, target: PlacementTarget, addCategory: string | null) =>
    invoke<PlacementPreview>('preview_note_placement', { id, target, addCategory }),
  /** In-book notes `id` can be placed after, in Book View order; read-only. */
  placementTargets: (id: string) => invoke<PlacementTargetNote[]>('placement_targets', { id }),
  /** Takes the note (and by scope the rest of its section) out of the book; nothing is deleted. */
  removeNoteFromBook: (id: string, scope: RemovalScope) =>
    invoke<NoteRemoval>('remove_note_from_book', { id, scope }),
  /** What `removeNoteFromBook` would do; read-only. */
  previewNoteRemoval: (id: string, scope: RemovalScope) =>
    invoke<NoteRemovalPreview>('preview_note_removal', { id, scope }),
};
