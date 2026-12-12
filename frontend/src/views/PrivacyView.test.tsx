import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { PrivacyView } from './PrivacyView';
import { formatDateTime } from '../lib/formatDate';
import type { LockedNote, PolicyOverview } from '../types';

const apiMocks = vi.hoisted(() => ({
  policyOverview: vi.fn(),
}));

vi.mock('../lib/api', () => ({ api: apiMocks }));

const EFFECTIVE_AT = '2026-12-11T10:00:00Z';

function lockedNote(overrides: Partial<LockedNote> & Pick<LockedNote, 'id' | 'title'>): LockedNote {
  return {
    mode: 'fact_check_gate',
    unlock_effective_at: EFFECTIVE_AT,
    unlock_target: 'none',
    ...overrides,
  };
}

function overviewWith(lockedNotes: LockedNote[]): PolicyOverview {
  return {
    hidden_notes: [],
    search_excluded_notes: [],
    publish_excluded_notes: [],
    archived_notes: [],
    locked_notes: lockedNotes,
    pin_locked_notes: [],
    pending_deletion: [],
    hidden_categories: [],
    notes_hidden_categories: [],
    search_excluded_categories: [],
    publish_excluded_categories: [],
    unlock_delay_hours: 24,
    confirmation_delay_hours: 24,
  };
}

const effectiveLabel = formatDateTime(EFFECTIVE_AT);

beforeEach(() => {
  apiMocks.policyOverview.mockResolvedValue(overviewWith([
    lockedNote({ id: 'a', title: 'Removing', mode: 'unlock_delay', unlock_target: 'none' }),
    lockedNote({ id: 'b', title: 'Weakening', mode: 'fact_check_gate', unlock_target: 'unlock_delay' }),
    lockedNote({ id: 'c', title: 'Plain', mode: 'unlock_delay', unlock_effective_at: null, unlock_target: 'none' }),
  ]));
});

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe('PrivacyView locked notes', () => {
  it('says "unlocks" only when the pending request removes the lock', async () => {
    render(<PrivacyView />);
    await screen.findByText('Removing');

    expect(screen.getByText(`unlocks ${effectiveLabel}`)).toBeTruthy();
  });

  it('says "becomes" with the target mode when the request only weakens the lock', async () => {
    render(<PrivacyView />);
    await screen.findByText('Weakening');

    expect(screen.getByText(`becomes unlock delay ${effectiveLabel}`)).toBeTruthy();
  });

  it('shows no pending tag when nothing is pending', async () => {
    render(<PrivacyView />);
    await screen.findByText('Plain');

    // Only "Removing" and "Weakening" carry a pending-change tag.
    expect(screen.getAllByText(/^unlocks |^becomes /)).toHaveLength(2);
  });
});
