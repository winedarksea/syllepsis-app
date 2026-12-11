// Typed wrappers for the Notebox badge commands (tauri commands/notebox_badges.rs).

import { invoke } from './ipcTiming';
import type { NoteboxBadge } from '../types';

export const noteboxBadgesApi = {
  /** One call per visible page: badges for each id the book holds (an empty list for none). */
  noteboxBadges: (ids: string[]) =>
    invoke<Partial<Record<string, NoteboxBadge[]>>>('notebox_badges', { ids }),
  /** Counts one open on this device (device-local history, never written to the book). */
  recordNoteOpen: (id: string) => invoke<void>('record_note_open', { id }),
};
