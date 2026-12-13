// Notes the writer placed other notes after during this session, newest first. Memory only: the
// picker re-checks each id against the book's current targets, so a note that was trashed, left
// the book or belongs to another book simply drops out of "Recently used".

import { PLACEMENT_DIALOG_CONFIG } from './placementDialogConfig';

let recentTargetNoteIds: string[] = [];

export function rememberPlacementTarget(noteId: string) {
  recentTargetNoteIds = [noteId, ...recentTargetNoteIds.filter((id) => id !== noteId)]
    .slice(0, PLACEMENT_DIALOG_CONFIG.recentTargetsMaxCount);
}

export function recentPlacementTargetIds(): readonly string[] {
  return recentTargetNoteIds;
}

/** Tests only. */
export function forgetRecentPlacementTargets() {
  recentTargetNoteIds = [];
}
