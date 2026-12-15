import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TrashView } from './TrashView';
import { useStore } from '../lib/store';
import { keepQuestionDraft, newQuestionDraftKey, readQuestionDraft } from './open-questions/questionDrafts';
import type { PendingDeletion, PolicyOverview } from '../types';

const apiMocks = vi.hoisted(() => ({
  policyOverview: vi.fn(),
  getBookConfig: vi.fn(),
  restoreNote: vi.fn(),
  purgeExpired: vi.fn(),
  purgeAllTrash: vi.fn(),
}));

vi.mock('../lib/api', () => ({
  api: {
    policyOverview: apiMocks.policyOverview,
    getBookConfig: apiMocks.getBookConfig,
    restoreNote: apiMocks.restoreNote,
    purgeExpired: apiMocks.purgeExpired,
    purgeAllTrash: apiMocks.purgeAllTrash,
  },
}));

vi.mock('../components/Icon', () => ({
  Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span>,
}));

const MILLISECONDS_PER_DAY = 86_400_000;

function pending(id: string, title: string): PendingDeletion {
  return {
    id,
    title,
    marked_at: '2026-07-01T00:00:00Z',
    purge_at: '2026-07-30T00:00:00Z',
  };
}

function overview(pendingDeletion: PendingDeletion[]): PolicyOverview {
  return {
    hidden_notes: [],
    search_excluded_notes: [],
    publish_excluded_notes: [],
    archived_notes: [],
    locked_notes: [],
    pin_locked_notes: [],
    pending_deletion: pendingDeletion,
    hidden_categories: [],
    notes_hidden_categories: [],
    search_excluded_categories: [],
    publish_excluded_categories: [],
    unlock_delay_hours: 24,
    confirmation_delay_hours: 24,
  };
}

function purgeOutcome(purged: string[], skipped: string[] = []) {
  return { purged, skipped_awaiting_confirmation_delay: skipped, unlocked: [] };
}

beforeEach(() => {
  useStore.setState({ openEditor: vi.fn() });
  apiMocks.policyOverview.mockResolvedValue(overview([pending('n1', 'Doomed Note')]));
  apiMocks.getBookConfig.mockResolvedValue({ cleanup: { deletion_delay_days: 14 } });
  apiMocks.restoreNote.mockResolvedValue({});
  apiMocks.purgeExpired.mockResolvedValue(purgeOutcome(['n1']));
  apiMocks.purgeAllTrash.mockResolvedValue(purgeOutcome(['n1']));
});

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe('TrashView', () => {
  it('drops question drafts about the notes it deletes for good, and only those', async () => {
    const aboutPurged = newQuestionDraftKey('n1', 'kept');
    const aboutOthers = newQuestionDraftKey('kept', 'other');
    keepQuestionDraft(aboutPurged, 'Quotes n1', ['n1', 'kept']);
    keepQuestionDraft(aboutOthers, 'Quotes others', ['kept', 'other']);
    render(<TrashView />);
    fireEvent.click(await screen.findByRole('button', { name: 'Delete immediately' }));
    fireEvent.click(screen.getByRole('button', { name: 'Confirm' }));
    await waitFor(() => expect(readQuestionDraft(aboutPurged)).toBeNull());
    expect(readQuestionDraft(aboutOthers)).toBe('Quotes others');
  });

  it('restores a pending-deletion note via restoreNote', async () => {
    render(<TrashView />);

    expect(await screen.findByText('Doomed Note')).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Restore' }));

    await waitFor(() => expect(apiMocks.restoreNote).toHaveBeenCalledWith('n1'));
  });

  it('shows the restore notice for a restored merged source', async () => {
    apiMocks.restoreNote.mockResolvedValue({ restore_notice: 'It was merged into Target; place it again.' });
    render(<TrashView />);
    await screen.findByText('Doomed Note');

    fireEvent.click(screen.getByRole('button', { name: 'Restore' }));

    expect(await screen.findByText('Restored. It was merged into Target; place it again.')).toBeTruthy();
  });

  it('reports unreadable note files left by a purge', async () => {
    apiMocks.purgeExpired.mockResolvedValue({ ...purgeOutcome(['n1']), unreadable_note_file_count: 2 });
    render(<TrashView />);
    await screen.findByText('Doomed Note');

    fireEvent.click(screen.getByRole('button', { name: 'Sweep now' }));

    expect(await screen.findByText(/2 note files could not be read and were left alone/)).toBeTruthy();
  });

  it('reports a rejected deletion delay from a purge', async () => {
    apiMocks.purgeExpired.mockResolvedValue({
      ...purgeOutcome([]),
      deletion_delay_rejected: 'cleanup.deletion_delay_days must be at least 1',
    });
    render(<TrashView />);
    await screen.findByText('Doomed Note');

    fireEvent.click(screen.getByRole('button', { name: 'Sweep now' }));

    expect(await screen.findByText(
      /Delay-based purge skipped: cleanup\.deletion_delay_days must be at least 1/,
    )).toBeTruthy();
  });

  it('sweeps expired notes via purgeExpired', async () => {
    render(<TrashView />);
    await screen.findByText('Doomed Note');

    fireEvent.click(screen.getByRole('button', { name: 'Sweep now' }));

    await waitFor(() => expect(apiMocks.purgeExpired).toHaveBeenCalledTimes(1));
  });

  it('requires confirmation before deleting the whole trash', async () => {
    render(<TrashView />);
    await screen.findByText('Doomed Note');

    fireEvent.click(screen.getByRole('button', { name: 'Delete immediately' }));
    expect(apiMocks.purgeAllTrash).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole('button', { name: 'Confirm' }));
    await waitFor(() => expect(apiMocks.purgeAllTrash).toHaveBeenCalledTimes(1));
  });

  it('reports lock-mode notes kept back by the confirmation delay', async () => {
    apiMocks.purgeAllTrash.mockResolvedValue(purgeOutcome([], ['n1']));
    render(<TrashView />);
    await screen.findByText('Doomed Note');

    fireEvent.click(screen.getByRole('button', { name: 'Delete immediately' }));
    fireEvent.click(screen.getByRole('button', { name: 'Confirm' }));

    expect(await screen.findByText(/1 locked note kept until the confirmation delay passes/)).toBeTruthy();
  });

  it('shows an empty state with the configured delay when trash is empty', async () => {
    apiMocks.policyOverview.mockResolvedValue(overview([]));
    render(<TrashView />);

    expect(await screen.findByText('Trash is empty')).toBeTruthy();
    expect(screen.getByText(/wait here for 14 days before being removed, and can be restored/)).toBeTruthy();
  });

  it('renders rows in the shared list column with the purge countdown and deletion date', async () => {
    // Just under three days ahead so the ceil-to-days countdown reads exactly 3 at render time.
    const purgeInJustUnderThreeDays = new Date(Date.now() + 3 * MILLISECONDS_PER_DAY - 60_000).toISOString();
    apiMocks.policyOverview.mockResolvedValue(overview([
      { ...pending('n1', 'Doomed Note'), purge_at: purgeInJustUnderThreeDays },
    ]));
    const { container } = render(<TrashView />);
    await screen.findByText('Doomed Note');

    const row = container.querySelector('.list-row-column .list-row');
    expect(row?.querySelector('.list-row__heading .list-row__title')?.textContent).toBe('Doomed Note');
    const metaLine = row?.querySelector('.list-row__meta-line');
    expect(metaLine?.querySelector('span')?.textContent).toBe('Purges in 3 days');
    const deletionDate = metaLine?.querySelector('time.list-row__date');
    expect(deletionDate?.getAttribute('dateTime')).toBe('2026-07-01T00:00:00Z');
    const expectedDeletionDateText = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium' })
      .format(Date.parse('2026-07-01T00:00:00Z'));
    expect(deletionDate?.textContent).toBe(expectedDeletionDateText);
  });
});
