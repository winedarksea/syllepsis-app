// Listens for the backend `note-embedded` event, sent after the embedding worker writes a note's
// vectors. Views built on embeddings (related notes) use it to refetch instead of polling.

import { useBookEvent } from './useBackendEvent';
import type { NoteEmbedded } from '../types';

/** Mirrors syllepsis_tauri::NOTE_EMBEDDED_EVENT. */
export const NOTE_EMBEDDED_EVENT = 'note-embedded';

/** Calls `onEmbedded` for each note embedded in the currently open book. */
export function useNoteEmbedded(onEmbedded: (embedded: NoteEmbedded) => void) {
  useBookEvent(NOTE_EMBEDDED_EVENT, onEmbedded);
}
