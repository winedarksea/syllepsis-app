// The Statistics tiles as data: each tile names its label and how to read its value (and optional
// detail line and progress bar) from one source object. StatTileGrid renders any list of these.

import type { BookStats, OperationalActivitySummary } from '../../types';

export interface StatTileDefinition<Source> {
  /** Stable React key, also exposed as data-stat-tile for tests and e2e checks. */
  key: string;
  label: string;
  value: (source: Source) => string | number;
  detail?: (source: Source) => string | undefined;
  /** 0–100 share drawn as a bar under the value; null (nothing to divide by) draws no bar. */
  progressPercent?: (source: Source) => number | null;
}

/** Shown in place of a value that is still loading or could not be read. */
export const STAT_VALUE_UNAVAILABLE = '—';

/**
 * `part` as a whole percent of `total`, rounded down so 100% means every note, never "almost all".
 * Null when there is nothing to divide by.
 */
export function wholePercentOf(part: number, total: number): number | null {
  if (!(total > 0)) return null;
  // Multiply before dividing: (29 / 100) * 100 is 28.999… in floating point and would floor to 28.
  return Math.floor((part * 100) / total);
}

function formatPercent(percent: number | null): string {
  return percent === null ? STAT_VALUE_UNAVAILABLE : `${percent}%`;
}

/**
 * Open and overdue counts both come from the Tasks list (not book stats), so the tile's two numbers
 * share one definition of a task and the same hidden/locked filtering.
 */
export type OpenTaskCountState =
  | { status: 'loading' }
  | { status: 'loaded'; count: number; overdueCount: number }
  | { status: 'failed' };

export interface BookProgressSource {
  stats: BookStats;
  openTasks: OpenTaskCountState;
}

const categorizedNoteCount = (stats: BookStats) => stats.total_notes - stats.uncategorized_notes;

/** The three figures Statistics leads with: how much of the book is placed, tagged, and still to do. */
export const BOOK_PROGRESS_TILES: readonly StatTileDefinition<BookProgressSource>[] = [
  {
    key: 'in-book',
    label: 'In book',
    value: ({ stats }) => formatPercent(wholePercentOf(stats.sorted_notes, stats.total_notes)),
    detail: ({ stats }) => `${stats.sorted_notes} of ${stats.total_notes} notes placed`,
    progressPercent: ({ stats }) => wholePercentOf(stats.sorted_notes, stats.total_notes),
  },
  {
    key: 'categorized',
    label: 'Categorized',
    value: ({ stats }) => formatPercent(wholePercentOf(categorizedNoteCount(stats), stats.total_notes)),
    detail: ({ stats }) => `${categorizedNoteCount(stats)} of ${stats.total_notes} notes have a category`,
    progressPercent: ({ stats }) => wholePercentOf(categorizedNoteCount(stats), stats.total_notes),
  },
  {
    key: 'open-tasks',
    label: 'Open tasks',
    value: ({ openTasks }) => (openTasks.status === 'loaded' ? openTasks.count : STAT_VALUE_UNAVAILABLE),
    detail: ({ openTasks }) => {
      if (openTasks.status === 'failed') return 'Could not read the task list';
      if (openTasks.status === 'loading') return 'Counting tasks…';
      return openTasks.overdueCount > 0 ? `${openTasks.overdueCount} overdue` : 'None overdue';
    },
  },
];

export const BOOK_OVERVIEW_TILES: readonly StatTileDefinition<BookStats>[] = [
  { key: 'total', label: 'Total notes', value: (stats) => stats.total_notes },
  { key: 'not-in-book', label: 'Not in book', value: (stats) => stats.unsorted_notes, detail: () => 'in Notebox' },
  { key: 'categories', label: 'Categories', value: (stats) => stats.total_categories },
  { key: 'starred', label: 'Starred', value: (stats) => stats.starred_notes },
  { key: 'hidden', label: 'Hidden', value: (stats) => stats.hidden_notes },
  { key: 'archived', label: 'Archived', value: (stats) => stats.archived_notes },
  { key: 'with-location', label: 'With location', value: (stats) => stats.notes_with_location },
  { key: 'avg-words', label: 'Avg word count', value: (stats) => stats.avg_word_count, detail: () => 'per note' },
  { key: 'with-attachments', label: 'With attachments', value: (stats) => stats.notes_with_attachments },
  { key: 'ai-generated', label: 'AI-generated', value: (stats) => stats.ai_generated_notes },
  { key: 'created-week', label: 'Created this week', value: (stats) => stats.created_this_week, detail: () => 'last 7 days' },
  { key: 'updated-week', label: 'Updated this week', value: (stats) => stats.updated_this_week, detail: () => 'last 7 days' },
  { key: 'core-priority', label: 'Core priority', value: (stats) => stats.core_priority_notes },
  {
    key: 'scheduled-deletion',
    label: 'Scheduled for deletion',
    value: (stats) => stats.scheduled_for_deletion,
    detail: () => 'in trash, pending purge',
  },
];

export const OPERATIONAL_ACTIVITY_TILES: readonly StatTileDefinition<OperationalActivitySummary>[] = [
  {
    key: 'external-updates',
    label: 'External updates',
    value: ({ activity }) => activity.external_updates_24h,
    detail: ({ activity }) => `${activity.external_updates_7d} unique files in 7 days`,
  },
  {
    key: 'updated-notes',
    label: 'Updated notes',
    value: ({ activity }) => activity.external_note_updates_24h,
    detail: () => 'external updates in 24 hours',
  },
  {
    key: 'remote-merges',
    label: 'Remote Loro merges',
    value: ({ activity }) => activity.remote_loro_merges_7d,
    detail: () => 'last 7 days',
  },
  {
    key: 'conflict-copies',
    label: 'Conflict copies',
    value: ({ activity }) => activity.conflict_copies_7d,
    detail: () => 'last 7 days',
  },
];

export const REPOSITORY_HEALTH_TILES: readonly StatTileDefinition<OperationalActivitySummary>[] = [
  {
    key: 'git-changes',
    label: 'Git changes',
    value: ({ git }) => git.changed_file_count,
    detail: ({ git }) => (git.is_repository
      ? `${git.commit_safe_note_change_count} note files commit-ready`
      : 'not a git repository'),
  },
  {
    key: 'git-branch',
    label: 'Git branch',
    value: ({ git }) => git.branch ?? STAT_VALUE_UNAVAILABLE,
    detail: ({ git }) => (git.available ? 'repository status' : 'git unavailable'),
  },
  {
    key: 'cloud-providers',
    label: 'Cloud providers',
    value: ({ cloud }) => `${cloud.connected_provider_count}`,
    detail: ({ cloud }) => (cloud.connected_provider_names.length > 0
      ? cloud.connected_provider_names.join(', ')
      : 'none connected'),
  },
  {
    key: 'crdt-sidecars',
    label: 'CRDT sidecars',
    value: ({ crdt }) => `${crdt.loro_sidecar_coverage_percent}%`,
    detail: ({ crdt }) => `${crdt.sidecar_count}/${crdt.note_count} notes, ${crdt.backend}`,
  },
];
