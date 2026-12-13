// What "Name this cluster" will do, before it does it: which members gain the category and which
// already have it, plus the words for each note's outcome once core has answered.

import type { GraphAnalysisNode } from '../../types';
import type { BulkCategoryNoteOutcome } from '../../types/placement';

export interface ClusterCategoryPreviewRow {
  noteId: string;
  alreadyTagged: boolean;
}

export interface ClusterCategoryPreview {
  category: string;
  /** Every member, in the order given. */
  rows: ClusterCategoryPreviewRow[];
  notesGainingCategory: string[];
}

export function clusterCategoryPreview(members: readonly GraphAnalysisNode[], category: string): ClusterCategoryPreview {
  const rows = members.map((member) => ({ noteId: member.id, alreadyTagged: member.categories.includes(category) }));
  return {
    category,
    rows,
    notesGainingCategory: rows.filter((row) => !row.alreadyTagged).map((row) => row.noteId),
  };
}

export function reportOutcomeText(outcome: BulkCategoryNoteOutcome): string {
  switch (outcome.kind) {
    case 'added':
      return 'Added';
    case 'already_tagged':
      return 'Already had it';
    case 'failed':
      return `Not changed: ${outcome.reason}`;
  }
}
