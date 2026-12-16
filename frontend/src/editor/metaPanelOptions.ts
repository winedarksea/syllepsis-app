// Option lists and date formatting for MetaPanel (kept apart from its components so the
// component files only export components).

import { formatDateTime } from '../lib/formatDate';
import type { ClassificationKind, LockMode, NoteStatus, PriorKind, Priority } from '../types';

export const CLASSIFICATION_KINDS: ClassificationKind[] = [
  'note', 'qa', 'reference', 'quote', 'code', 'todo', 'idea',
  'hypothesis', 'factual_claim', 'rule_or_requirement', 'principle', 'preference',
  'procedure', 'context', 'analysis_or_interpretation', 'narrative',
];
export const PRIORITIES: Priority[] = ['standard', 'important', 'core'];
/** The rule an editing lock puts on body changes; the PIN lock is separate (Privacy). */
export const EDITING_LOCK_LABELS: Record<LockMode, string> = {
  none: 'None',
  unlock_delay: 'Unlock delay',
  fact_check_gate: 'Fact-check gate',
};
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

export { localDateString } from '../lib/localDate';

export function formatDateShort(iso?: string): string {
  return formatDateTime(iso, 'monthDay');
}
