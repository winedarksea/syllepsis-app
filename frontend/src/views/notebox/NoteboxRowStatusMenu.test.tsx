// "Finish with follow-up…" in a Notebox row's status menu: offered as the Tasks view offers it,
// from the handoff state a list preview carries, with the items read from the whole stored note.

import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../../lib/api';
import type { NoteDto, NoteStatus, TaskHandoffRecord } from '../../types';
import { noteboxNoteFixture } from '../noteboxTestFixtures';
import { NoteboxRowStatusMenu } from './NoteboxRowStatusMenu';

vi.mock('@tauri-apps/api/app', () => ({ onBackButtonPress: vi.fn() }));
vi.mock('../../lib/api', () => ({ api: { getNote: vi.fn(), setNoteWorkflowStatus: vi.fn(), finishTaskWithFollowUp: vi.fn() } }));

const HANDOFF: TaskHandoffRecord = {
  follow_up_id: 'follow-up', handed_off_on: '2026-12-10',
  completed_count: 1, carried_count: 1, new_count: 0, left_behind_count: 0, reopened: false,
};

function taskPreview(status: NoteStatus | undefined, overrides: Partial<NoteDto> = {}, handoffs: TaskHandoffRecord[] = []): NoteDto {
  const task = noteboxNoteFixture({ id: 'task', title: 'Order compost', classification: 'todo' });
  task.metadata.status = status;
  if (handoffs.length > 0) task.metadata.handoff = { handed_off_to: handoffs };
  return { ...task, body: '- [x] buy bags\n- [ ] book', body_is_preview: true, ...overrides };
}

function openStatusMenu(note: NoteDto) {
  render(
    <NoteboxRowStatusMenu
      note={note} noteTitle={note.title} statusTextId="status" onStatusChanged={vi.fn()} onFinishedWithFollowUp={vi.fn()}
    />,
  );
  fireEvent.click(screen.getByRole('button', { name: /^Status of Order compost/ }));
}
const followUpEntry = () => screen.queryByRole('menuitem', { name: /follow-up…$/ });

beforeEach(() => {
  vi.mocked(api.getNote).mockResolvedValue({
    ...taskPreview('open'), body: '- [x] buy bags\n- [ ] book the van\n- [ ] past the cut\n', body_is_preview: false,
  });
});
afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe('the follow-up entry of a row\'s status menu', () => {
  it('opens the dialog with the open items of the whole note, not of the preview', async () => {
    openStatusMenu(taskPreview('open'));
    fireEvent.click(screen.getByRole('menuitem', { name: 'Finish with follow-up…' }));

    const dialog = await screen.findByRole('dialog', { name: 'Finish “Order compost”?' });
    expect(within(dialog).getAllByRole('checkbox')).toHaveLength(2);
    expect(within(dialog).getByRole('checkbox', { name: 'past the cut' })).toBeTruthy();
    expect(api.getNote).toHaveBeenCalledWith('task');
    expect(api.setNoteWorkflowStatus).not.toHaveBeenCalled();
  });

  it('is offered as in Tasks: not while a handoff is current, again after a reopening', () => {
    openStatusMenu(taskPreview('done', {}, [HANDOFF]));
    expect(followUpEntry()).toBeNull();
    cleanup();
    openStatusMenu(taskPreview('cancelled'));
    expect(followUpEntry()).toBeNull();
    cleanup();
    openStatusMenu(taskPreview('done'));
    expect(followUpEntry()?.textContent).toBe('Add a follow-up…');
    cleanup();
    openStatusMenu(taskPreview('active', {}, [{ ...HANDOFF, reopened: true }]));
    expect(followUpEntry()?.textContent).toBe('Finish with follow-up…');
  });

  it('is not offered for a locked task, whose items cannot be copied', () => {
    openStatusMenu(taskPreview('open', { pin_locked: true, unlocked: true }));
    expect(followUpEntry()).toBeNull();
  });
});
