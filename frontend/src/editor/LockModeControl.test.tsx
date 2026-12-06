import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { NoteDto } from '../types';
import { LockModeControl } from './LockModeControl';

const apiMocks = vi.hoisted(() => ({
  setNoteLock: vi.fn(),
  cancelNoteUnlockRequest: vi.fn(),
  noteUnlockEffectiveAt: vi.fn(),
}));

vi.mock('../lib/api', () => ({ api: apiMocks }));

function lockedNote(unlockRequestedAt?: string): NoteDto {
  return {
    id: 'note-1',
    type: 'note',
    title: 'Guarded',
    summary: '',
    body: 'Body',
    categories: [],
    sorted: false,
    metadata: {
      classification: {
        kind: 'note',
        basis: 'none',
        checkability: 'none',
        stability: 'evolving',
        priority: 'standard',
        starred: false,
        stylistic_elements: [],
      },
      dates: { created: '2026-06-01T00:00:00Z', updated: '2026-06-01T00:00:00Z' },
      authorship: {},
      packs: {},
      kanban: {},
      lifecycle: { lock: 'unlock_delay', unlock_requested_at: unlockRequestedAt },
    },
  };
}

beforeEach(() => {
  apiMocks.noteUnlockEffectiveAt.mockResolvedValue('2099-01-02T12:00:00Z');
  apiMocks.cancelNoteUnlockRequest.mockResolvedValue(lockedNote());
  apiMocks.setNoteLock.mockResolvedValue(lockedNote('2099-01-01T12:00:00Z'));
});

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe('LockModeControl', () => {
  it('shows no pending state for a plainly locked note', () => {
    render(<LockModeControl note={lockedNote()} onChange={vi.fn()} />);
    expect(screen.queryByText(/unlock requested/i)).toBeNull();
    expect(apiMocks.noteUnlockEffectiveAt).not.toHaveBeenCalled();
  });

  it('requests removal through setNoteLock and passes the returned note on', async () => {
    const onChange = vi.fn();
    render(<LockModeControl note={lockedNote()} onChange={onChange} />);

    fireEvent.change(screen.getByRole('combobox', { name: 'Lock mode' }), { target: { value: 'none' } });

    await waitFor(() => expect(onChange).toHaveBeenCalledTimes(1));
    expect(apiMocks.setNoteLock).toHaveBeenCalledWith('note-1', 'none');
  });

  it('shows when a pending unlock takes effect and cancels it', async () => {
    const onChange = vi.fn();
    render(<LockModeControl note={lockedNote('2099-01-01T12:00:00Z')} onChange={onChange} />);

    expect(await screen.findByText(/unlock requested — takes effect at/i)).toBeTruthy();
    expect((screen.getByRole('combobox', { name: 'Lock mode' }) as HTMLSelectElement).value).toBe('unlock_delay');

    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(apiMocks.cancelNoteUnlockRequest).toHaveBeenCalledWith('note-1'));
    await waitFor(() => expect(onChange).toHaveBeenCalledTimes(1));
  });

  it('offers to finish a due unlock request', async () => {
    apiMocks.noteUnlockEffectiveAt.mockResolvedValue('2000-01-02T12:00:00Z');
    render(<LockModeControl note={lockedNote('2000-01-01T12:00:00Z')} onChange={vi.fn()} />);

    fireEvent.click(await screen.findByRole('button', { name: 'Finish unlock' }));
    await waitFor(() => expect(apiMocks.setNoteLock).toHaveBeenCalledWith('note-1', 'none'));
  });
});
