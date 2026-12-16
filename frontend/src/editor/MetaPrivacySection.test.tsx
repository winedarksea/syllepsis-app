// PIN-locking a note deletes the questions about it, so the writer is asked first, but only when
// there is something to lose or that cannot be told.

import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { useConfirmDialogStore } from '../lib/confirmDialogStore';
import { usePinLockStore } from '../lib/pinLock';
import type { NoteDto, OpenQuestion } from '../types';
import { unlockedNote } from './editorTestFixtures';
import { MetaPrivacySection } from './MetaPrivacySection';

const mocks = vi.hoisted(() => ({
  listOpenQuestions: vi.fn<() => Promise<OpenQuestion[]>>(),
  setNotePinLocked: vi.fn<(id: string, locked: boolean) => Promise<NoteDto>>(),
}));
vi.mock('../lib/api', () => ({ api: mocks }));
vi.mock('../components/Icon', () => ({ Icon: () => null }));

const NOTE = unlockedNote({ id: 'arc' });
const PIN_BUTTON = /^(Lock with PIN|Remove PIN lock)$/;

function question(id: string, firstNoteId: string, secondNoteId: string, resolvedAt: string | null = null): OpenQuestion {
  const side = (noteId: string) => ({ note_id: noteId, title: noteId, heading_slug: null, merged_from_note_id: null });
  return {
    id, first: side(firstNoteId), second: side(secondNoteId), text: 'Which is right?',
    created_at: '2026-12-01T00:00:00Z', updated_at: '2026-12-01T00:00:00Z', resolved_at: resolvedAt,
  };
}

const pendingDialog = () => useConfirmDialogStore.getState().pendingRequests[0];
const answer = (accepted: true | null) => act(async () => {
  useConfirmDialogStore.getState().answerRequest(pendingDialog().requestId, accepted);
});
const saveBeforeLockChange = vi.fn(async () => true);

function clickLock(note: NoteDto = NOTE) {
  render(
    <MetaPrivacySection
      note={note} isOpen onToggle={() => {}} patchMeta={() => {}} onPersistedChange={() => {}}
      saveBeforeLockChange={saveBeforeLockChange}
    />,
  );
  fireEvent.click(screen.getByRole('button', { name: PIN_BUTTON }));
}

beforeEach(() => {
  cleanup();
  vi.clearAllMocks();
  useConfirmDialogStore.getState().cancelAllPendingRequests();
  usePinLockStore.setState({
    status: { configured: true, hint: null, unlocked: true, idle_relock_minutes: 5, remembered_key_available: false, notes_recovered_from_stale_base: [] },
  });
  mocks.setNotePinLocked.mockImplementation(async (_id, locked) => ({ ...NOTE, pin_locked: locked }));
});

describe('PIN-locking a note', () => {
  it('names how many questions go, resolved ones included, and locks once agreed', async () => {
    mocks.listOpenQuestions.mockResolvedValue([
      question('a', 'arc', 'bench'), question('b', 'bench', 'arc', '2026-12-02T00:00:00Z'), question('c', 'bench', 'cables'),
    ]);
    clickLock();
    await waitFor(() => expect(pendingDialog()).toBeTruthy());
    expect(pendingDialog().message).toMatch(/permanently deletes the 2 questions .*may quote the note/);
    expect(mocks.setNotePinLocked).not.toHaveBeenCalled();
    await answer(true);
    await waitFor(() => expect(mocks.setNotePinLocked).toHaveBeenCalledWith('arc', true));
  });

  it('changes nothing when the writer declines', async () => {
    mocks.listOpenQuestions.mockResolvedValue([question('a', 'arc', 'bench')]);
    clickLock();
    await waitFor(() => expect(pendingDialog()).toBeTruthy());
    expect(pendingDialog().message).toContain('the 1 question for review');
    await answer(null);
    await waitFor(() => expect((screen.getByRole('button', { name: PIN_BUTTON }) as HTMLButtonElement).disabled).toBe(false));
    expect(mocks.setNotePinLocked).not.toHaveBeenCalled();
    expect(saveBeforeLockChange).not.toHaveBeenCalled();
  });

  it('asks nothing without questions about the note, or when removing the lock', async () => {
    mocks.listOpenQuestions.mockResolvedValue([question('c', 'bench', 'cables')]);
    clickLock();
    await waitFor(() => expect(mocks.setNotePinLocked).toHaveBeenCalledWith('arc', true));
    cleanup();
    mocks.listOpenQuestions.mockClear();
    clickLock({ ...NOTE, pin_locked: true, unlocked: true });
    await waitFor(() => expect(mocks.setNotePinLocked).toHaveBeenLastCalledWith('arc', false));
    expect(mocks.listOpenQuestions).not.toHaveBeenCalled();
    expect(pendingDialog()).toBeUndefined();
  });

  it('still asks, without a number, when the questions cannot be looked up', async () => {
    const consoleError = vi.spyOn(console, 'error').mockImplementation(() => {});
    mocks.listOpenQuestions.mockRejectedValue(new Error('disk'));
    clickLock();
    await waitFor(() => expect(pendingDialog()).toBeTruthy());
    expect(pendingDialog().message).toMatch(/could not be looked up/);
    await answer(true);
    await waitFor(() => expect(mocks.setNotePinLocked).toHaveBeenCalledWith('arc', true));
    consoleError.mockRestore();
  });
});

describe('the Private preset and what it covers', () => {
  function renderPrivacy(lifecycle: NonNullable<NoteDto['metadata']['lifecycle']>) {
    const patchMeta = vi.fn();
    const note = { ...NOTE, metadata: { ...NOTE.metadata, lifecycle } };
    render(
      <MetaPrivacySection
        note={note} isOpen onToggle={() => {}} patchMeta={patchMeta} onPersistedChange={() => {}}
        saveBeforeLockChange={saveBeforeLockChange}
      />,
    );
    return patchMeta;
  }

  it('changes one effect without touching the others or the PIN', () => {
    const patchMeta = renderPrivacy({ hidden: true, archived: true });
    fireEvent.click(screen.getByRole('switch', { name: 'Exclude from search' }));
    expect(patchMeta).toHaveBeenCalledWith({ lifecycle: { hidden: true, archived: true, exclude_from_search: true } });
    expect(mocks.setNotePinLocked).not.toHaveBeenCalled();
  });

  it('shows a partial choice as Custom, and turns on all three from there', () => {
    const patchMeta = renderPrivacy({ hidden: true });
    const preset = screen.getByRole('checkbox', { name: 'Private' });
    expect(preset.getAttribute('aria-checked')).toBe('mixed');
    expect(preset.textContent).toContain('Custom');
    fireEvent.click(preset);
    expect(patchMeta).toHaveBeenCalledWith({
      lifecycle: { hidden: true, exclude_from_search: true, exclude_from_publish: true },
    });
  });

  it('says beside the disabled PIN button why it cannot be used', () => {
    usePinLockStore.setState({ status: null });
    renderPrivacy({});
    expect((screen.getByRole('button', { name: PIN_BUTTON }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByText('Set a PIN in Settings to protect this note.')).toBeTruthy();
  });
});
