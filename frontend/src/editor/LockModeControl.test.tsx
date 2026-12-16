import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { NoteDto } from '../types';
import { LockModeControl } from './LockModeControl';

const apiMocks = vi.hoisted(() => ({
  setNoteLock: vi.fn(),
  cancelNoteUnlockRequest: vi.fn(),
  noteUnlockEffectiveAt: vi.fn(),
  policyOverview: vi.fn(),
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

const savedFirst = () => Promise.resolve(true);

beforeEach(() => {
  apiMocks.policyOverview.mockResolvedValue({ unlock_delay_hours: 72, confirmation_delay_hours: 6 });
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
    render(<LockModeControl note={lockedNote()} onPersistedChange={vi.fn()} saveBeforeLockChange={savedFirst} />);
    expect(screen.queryByText(/unlock requested/i)).toBeNull();
    expect(apiMocks.noteUnlockEffectiveAt).not.toHaveBeenCalled();
  });

  it('requests removal through setNoteLock and passes the returned note on', async () => {
    const onChange = vi.fn();
    render(<LockModeControl note={lockedNote()} onPersistedChange={onChange} saveBeforeLockChange={savedFirst} />);

    fireEvent.change(screen.getByRole('combobox', { name: 'Editing lock' }), { target: { value: 'none' } });

    await waitFor(() => expect(onChange).toHaveBeenCalledTimes(1));
    expect(apiMocks.setNoteLock).toHaveBeenCalledWith('note-1', 'none');
  });

  it('shows when a pending unlock takes effect and cancels it', async () => {
    const onChange = vi.fn();
    render(<LockModeControl note={lockedNote('2099-01-01T12:00:00Z')} onPersistedChange={onChange} saveBeforeLockChange={savedFirst} />);

    expect(await screen.findByText(/unlock requested — takes effect at/i)).toBeTruthy();
    expect((screen.getByRole('combobox', { name: 'Editing lock' }) as HTMLSelectElement).value).toBe('unlock_delay');

    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(apiMocks.cancelNoteUnlockRequest).toHaveBeenCalledWith('note-1'));
    await waitFor(() => expect(onChange).toHaveBeenCalledTimes(1));
  });

  it('offers to finish a due unlock request', async () => {
    apiMocks.noteUnlockEffectiveAt.mockResolvedValue('2000-01-02T12:00:00Z');
    render(<LockModeControl note={lockedNote('2000-01-01T12:00:00Z')} onPersistedChange={vi.fn()} saveBeforeLockChange={savedFirst} />);

    fireEvent.click(await screen.findByRole('button', { name: 'Finish unlock' }));
    await waitFor(() => expect(apiMocks.setNoteLock).toHaveBeenCalledWith('note-1', 'none'));
  });

  it('shows a pending downgrade to unlock delay and finishes it once due', async () => {
    apiMocks.noteUnlockEffectiveAt.mockResolvedValue('2000-01-02T12:00:00Z');
    const note = lockedNote('2000-01-01T12:00:00Z');
    note.metadata.lifecycle = {
      lock: 'fact_check_gate',
      unlock_requested_at: '2000-01-01T12:00:00Z',
      unlock_request_target: 'unlock_delay',
    };
    render(<LockModeControl note={note} onPersistedChange={vi.fn()} saveBeforeLockChange={savedFirst} />);

    expect(await screen.findByText(/change to unlock delay request is due/i)).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Finish change' }));
    await waitFor(() => expect(apiMocks.setNoteLock).toHaveBeenCalledWith('note-1', 'unlock_delay'));
  });

  it('labels the unlock-delay option with the configured hours instead of a fixed 24 h', async () => {
    render(<LockModeControl note={lockedNote()} onPersistedChange={vi.fn()} saveBeforeLockChange={savedFirst} />);
    expect(await screen.findByRole('option', { name: 'Unlock delay (72 h)' })).toBeTruthy();
    expect(screen.queryByText(/24 h/)).toBeNull();
  });

  it('saves the editor before changing the lock', async () => {
    const order: string[] = [];
    const saveBeforeLockChange = vi.fn(async () => { order.push('save'); return true; });
    apiMocks.setNoteLock.mockImplementation(async () => { order.push('lock'); return lockedNote(); });
    render(<LockModeControl note={lockedNote()} onPersistedChange={vi.fn()} saveBeforeLockChange={saveBeforeLockChange} />);

    fireEvent.change(screen.getByRole('combobox', { name: 'Editing lock' }), { target: { value: 'fact_check_gate' } });

    await waitFor(() => expect(order).toEqual(['save', 'lock']));
  });

  it('does not change the lock and says why when the save fails', async () => {
    const onChange = vi.fn();
    render(<LockModeControl note={lockedNote()} onPersistedChange={onChange} saveBeforeLockChange={async () => false} />);

    fireEvent.change(screen.getByRole('combobox', { name: 'Editing lock' }), { target: { value: 'none' } });

    expect((await screen.findByRole('alert')).textContent).toMatch(/unsaved changes could not be saved/i);
    expect(apiMocks.setNoteLock).not.toHaveBeenCalled();
    expect(onChange).not.toHaveBeenCalled();
  });
});
