// The Notebox's multi-select actions. Each one reports every selected note on its own (done,
// unchanged, skipped with a reason, or failed with the error), so a partial failure is never
// silent; the caller shows the failures and keeps those notes selected for a retry.

import { api } from '../../lib/api';
import { describeError } from '../../lib/describeError';
import { placementApi } from '../../lib/placementApi';
import { noteListTitle } from '../../lib/utils';
import type { NoteDto } from '../../types';
import type { PlacementTarget } from '../../types/placement';
import { notePlaceableFromNotebox } from '../noteboxNoteState';

export type NoteboxBulkOutcome = 'done' | 'unchanged' | 'skipped' | 'failed';

export interface NoteboxBulkEntry {
  noteId: string;
  title: string;
  outcome: NoteboxBulkOutcome;
  /** Why it was skipped or failed. */
  reason?: string;
  /** The note as saved, when the action wrote it. */
  savedNote?: NoteDto;
}

export interface NoteboxBulkReport {
  /** "Add category #x", "Place under Heading", …: names the action in the report. */
  actionLabel: string;
  entries: NoteboxBulkEntry[];
  /** Problems after the writes (they stand), e.g. a publish exclusion refresh. */
  warnings: string[];
}

const ALREADY_IN_BOOK_REASON = 'Already in the book';
const LOCKED_NOTE_REASON = 'PIN-locked: unlock it to place it';
/** How placed notes after the first follow the one before (separate paragraphs, list order). */
const CHAINED_PLACEMENT_JOIN = 'new_paragraph';

function failedEntry(note: NoteDto, error: unknown): NoteboxBulkEntry {
  return { noteId: note.id, title: noteListTitle(note), outcome: 'failed', reason: describeError(error).summary };
}

export function bulkReportFailures(report: NoteboxBulkReport): NoteboxBulkEntry[] {
  return report.entries.filter((entry) => entry.outcome === 'failed' || entry.outcome === 'skipped');
}

/** Tag every note with `category` in one backend call. Throws (nothing written) when the
 * category itself is unusable; otherwise each note has its own outcome. */
export async function bulkAddCategory(notes: readonly NoteDto[], category: string): Promise<NoteboxBulkReport> {
  const report = await placementApi.bulkAddNoteCategory(notes.map((note) => note.id), category);
  const notesById = new Map(notes.map((note) => [note.id, note]));
  return {
    actionLabel: `Add category #${category}`,
    warnings: report.warnings,
    entries: report.notes.map((entry) => {
      const requested = notesById.get(entry.note_id);
      const title = requested ? noteListTitle(requested) : entry.note_id;
      switch (entry.outcome.kind) {
        case 'added':
          return { noteId: entry.note_id, title, outcome: 'done', savedNote: entry.note ?? undefined };
        case 'already_tagged':
          return { noteId: entry.note_id, title, outcome: 'unchanged', savedNote: entry.note ?? undefined };
        case 'failed':
          return { noteId: entry.note_id, title, outcome: 'failed', reason: entry.outcome.reason };
      }
    }),
  };
}

/** Place the notes under `category`'s heading in list order: the first opens the section, each
 * next one follows the last note placed. Notes already in the book are skipped (moving them would
 * reorder the book behind the writer's back); a failed note is reported and the chain goes on. */
export async function bulkPlaceUnderHeading(
  notes: readonly NoteDto[], category: string, headingLabel: string,
): Promise<NoteboxBulkReport> {
  const entries: NoteboxBulkEntry[] = [];
  const warnings: string[] = [];
  let lastPlacedNoteId: string | null = null;
  for (const note of notes) {
    const title = noteListTitle(note);
    if (note.sorted) {
      entries.push({ noteId: note.id, title, outcome: 'skipped', reason: ALREADY_IN_BOOK_REASON });
      continue;
    }
    if (!notePlaceableFromNotebox(note)) {
      entries.push({ noteId: note.id, title, outcome: 'skipped', reason: LOCKED_NOTE_REASON });
      continue;
    }
    const target: PlacementTarget = lastPlacedNoteId === null
      ? { kind: 'under_category', category }
      : { kind: 'after_note', after_id: lastPlacedNoteId, join: CHAINED_PLACEMENT_JOIN };
    try {
      const placed = await placementApi.placeNote(note.id, target, null);
      warnings.push(...placed.warnings);
      entries.push({ noteId: note.id, title, outcome: 'done', savedNote: placed.note });
      lastPlacedNoteId = note.id;
    } catch (error) {
      entries.push(failedEntry(note, error));
    }
  }
  return { actionLabel: `Place under ${headingLabel}`, entries, warnings };
}

/** "Keep as reference": out of To place and the badge, still searchable. */
export async function bulkKeepAsReference(notes: readonly NoteDto[]): Promise<NoteboxBulkReport> {
  const entries: NoteboxBulkEntry[] = [];
  for (const note of notes) {
    const title = noteListTitle(note);
    if (note.metadata.lifecycle?.reference_only) {
      entries.push({ noteId: note.id, title, outcome: 'unchanged' });
      continue;
    }
    if (note.sorted) {
      entries.push({ noteId: note.id, title, outcome: 'skipped', reason: ALREADY_IN_BOOK_REASON });
      continue;
    }
    try {
      entries.push({ noteId: note.id, title, outcome: 'done', savedNote: await api.setNoteReferenceOnly(note.id, true) });
    } catch (error) {
      entries.push(failedEntry(note, error));
    }
  }
  return { actionLabel: 'Keep as reference', entries, warnings: [] };
}

/** Move each note to Trash (recoverable there until the deletion delay passes). */
export async function bulkMoveToTrash(notes: readonly NoteDto[]): Promise<NoteboxBulkReport> {
  const entries: NoteboxBulkEntry[] = [];
  for (const note of notes) {
    try {
      entries.push({ noteId: note.id, title: noteListTitle(note), outcome: 'done', savedNote: await api.requestDeletion(note.id) });
    } catch (error) {
      entries.push(failedEntry(note, error));
    }
  }
  return { actionLabel: 'Move to Trash', entries, warnings: [] };
}
