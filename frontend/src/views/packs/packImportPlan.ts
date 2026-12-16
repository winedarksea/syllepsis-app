// What an import into this book will do, in the order a person should check it: notes edited here
// first, since only those can lose anything, then updates, then new notes.

import type { ImportNotePreview, ImportPreview, ImportReport, NoteResolution } from '../../types';
import { noteCountText } from '../../lib/noteCountText';

export const RESOLUTION_LABELS: Record<NoteResolution, string> = {
  skip: 'Skip (keep mine)',
  overwrite: 'Replace mine with the pack’s',
  merge: 'Merge both',
  commentary: 'Keep mine, add the pack’s as a proposal',
  duplicate: 'Keep mine, add the pack’s as a new note',
};

const RESOLUTION_CONSEQUENCES: Record<Exclude<NoteResolution, 'skip'>, (count: number) => string> = {
  overwrite: (count) => `${noteCountText(count)} edited here will be replaced.`,
  merge: (count) => `${noteCountText(count)} edited here will be merged with the pack’s text.`,
  commentary: (count) => `${noteCountText(count)} will get the pack’s text as a proposal.`,
  duplicate: (count) => `${noteCountText(count)} will be added beside yours.`,
};

export interface PackImportChoices {
  /** Updates and new notes the writer unticked. */
  leftOutNoteIds: ReadonlySet<string>;
  /** Per locally edited note; absent means Skip. */
  resolutions: Readonly<Record<string, NoteResolution>>;
}

export interface PackImportPlan {
  locallyEdited: ImportNotePreview[];
  updates: ImportNotePreview[];
  newNotes: ImportNotePreview[];
  /** Exactly the notes this import writes; a skipped edit is not among them. */
  selectedNoteIds: string[];
  /** Locally edited notes that stay as they are. */
  keptEditCount: number;
}

export function packImportPlan(preview: ImportPreview, choices: PackImportChoices): PackImportPlan {
  const withStatus = (status: ImportNotePreview['status']) => preview.notes.filter((note) => note.status === status);
  const locallyEdited = withStatus('locally_modified');
  const decided = locallyEdited.filter((note) => (choices.resolutions[note.id] ?? 'skip') !== 'skip');
  const updates = withStatus('update');
  const newNotes = withStatus('new');
  return {
    locallyEdited, updates, newNotes,
    selectedNoteIds: [
      ...decided,
      ...[...updates, ...newNotes].filter((note) => !choices.leftOutNoteIds.has(note.id)),
    ].map((note) => note.id),
    keptEditCount: locallyEdited.length - decided.length,
  };
}

/** What happens to the notes edited here, one sentence per outcome. */
export function localEditConsequences(plan: PackImportPlan, choices: PackImportChoices): string[] {
  const chosen = plan.locallyEdited.map((note) => choices.resolutions[note.id] ?? 'skip');
  const overriding = (Object.keys(RESOLUTION_CONSEQUENCES) as (keyof typeof RESOLUTION_CONSEQUENCES)[])
    .map((resolution) => ({ resolution, count: chosen.filter((choice) => choice === resolution).length }))
    .filter(({ count }) => count > 0)
    .map(({ resolution, count }) => RESOLUTION_CONSEQUENCES[resolution](count));
  const kept = plan.keptEditCount === 0 ? []
    : [plan.keptEditCount === 1 ? 'Your local edit will be kept.' : `Your ${plan.keptEditCount} local edits will be kept.`];
  return [...overriding, ...kept];
}

/** What an import did, for the line under its button. */
export function packImportReportText(report: ImportReport): string {
  const parts = [
    report.imported.length > 0 && `imported ${report.imported.length}`,
    report.overwritten.length > 0 && `replaced ${report.overwritten.length}`,
    report.merged.length > 0 && `merged ${report.merged.length}`,
    report.commentary_created.length > 0 && `${report.commentary_created.length} saved as proposals`,
    report.duplicated.length > 0 && `added ${report.duplicated.length} beside yours`,
    report.skipped_locally_modified.length > 0 && `skipped ${report.skipped_locally_modified.length} edited here`,
    report.skipped_pin_locked.length > 0 && `skipped ${report.skipped_pin_locked.length} PIN-locked`,
    report.skipped_merge_unavailable.length > 0 && `skipped ${report.skipped_merge_unavailable.length} that could not be merged`,
    report.created_categories.length > 0
      && `created ${report.created_categories.length} ${report.created_categories.length === 1 ? 'category' : 'categories'}`,
  ].filter((part): part is string => typeof part === 'string');
  if (parts.length === 0) return 'Nothing was imported.';
  const sentence = parts.join(', ');
  return `${sentence.charAt(0).toUpperCase()}${sentence.slice(1)}.`;
}
