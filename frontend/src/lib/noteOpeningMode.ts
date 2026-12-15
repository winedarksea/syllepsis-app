// The mode a note opens in. An opener that names a mode (Edit in a peek, a Search hit in Read, a new
// note) gets it. One that does not (a Notebox row, a followed link) gets the default: Edit for the
// writer's own notes, Read for an imported excerpt, so quoted text is not met as an editable draft.

import type { NoteDto, NoteScreenMode } from '../types';
import { noteSourceOf } from './noteSource';

export const DEFAULT_NOTE_OPENING_MODE: NoteScreenMode = 'edit';

export interface NoteOpeningRequest {
  mode: NoteScreenMode;
  /** True when the opener named no mode, so the note itself may decide. */
  modeIsDefault: boolean;
}

/** Reads only the loaded note, so opening costs no extra request. A PIN-locked excerpt counts too:
 * its placeholder looks the same in both modes, and it is in Read once unlocked. */
export function noteOpeningMode(note: Pick<NoteDto, 'metadata'>, { mode, modeIsDefault }: NoteOpeningRequest): NoteScreenMode {
  return modeIsDefault && noteSourceOf(note) ? 'read' : mode;
}
