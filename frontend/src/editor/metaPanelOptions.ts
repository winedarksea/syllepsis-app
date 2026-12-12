// Option lists and date formatting for MetaPanel (kept apart from its components so the
// component files only export components).

import { formatDateTime } from '../lib/formatDate';
import type { ClassificationKind, NoteStatus, PriorKind, Priority } from '../types';

export const CLASSIFICATION_KINDS: ClassificationKind[] = [
  'note', 'qa', 'reference', 'quote', 'code', 'todo', 'idea',
  'hypothesis', 'factual_claim', 'rule_or_requirement', 'principle', 'preference',
  'procedure', 'context', 'analysis_or_interpretation', 'narrative',
];
export const PRIORITIES: Priority[] = ['standard', 'important', 'core'];
export const NOTE_STATUSES: NoteStatus[] = [
  'open', 'active', 'needs_clarification', 'deferred', 'cancelled', 'done',
];
export const PRIOR_KINDS: PriorKind[] = [
  'new_paragraph', 'same_paragraph', 'indented_new_paragraph', 'bullet_point', 'numbered_list',
];

export function formatTimestamp(iso: string): string {
  if (!iso) return '—';
  return formatDateTime(iso);
}

export function localDateString(): string {
  const now = new Date();
  const month = String(now.getMonth() + 1).padStart(2, '0');
  const day = String(now.getDate()).padStart(2, '0');
  return `${now.getFullYear()}-${month}-${day}`;
}

export function formatDateShort(iso?: string): string {
  return formatDateTime(iso, 'monthDay');
}
