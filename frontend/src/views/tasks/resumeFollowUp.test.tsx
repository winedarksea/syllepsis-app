// A finish whose follow-up was saved while the task stayed open is resumed, from whichever control the
// writer uses next, with the same follow-up id and items; it is never started over or bypassed.

import { useEffect } from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../../lib/api';
import { useStore } from '../../lib/store';
import { useToastStore } from '../../lib/toastStore';
import type { BookInfo, FinishTaskWithFollowUpOutcome, NoteDto, NoteStatus } from '../../types';
import { forgetAllAttemptsForTests } from './finishTaskAttempts';
import { useFinishTaskFlow, type FinishTaskSubject } from './useFinishTaskFlow';

vi.mock('@tauri-apps/api/app', () => ({ onBackButtonPress: vi.fn() }));
vi.mock('../../lib/api', () => ({
  api: { getNote: vi.fn(), finishTaskWithFollowUp: vi.fn(), findUnfinishedFollowUp: vi.fn(), resolveNoteLink: vi.fn() },
}));

const SUBJECT: FinishTaskSubject = {
  noteId: 'task-1', title: 'Hang the swing', categories: [], bodyMarkdown: '- [x] measure\n- [ ] sand\n- [ ] sand\n',
};
const ALL_TICKED: FinishTaskSubject = {
  ...SUBJECT, bodyMarkdown: '- [x] measure\n- [x] sand\n- [x] sand\n', checklistProgress: { done: 3, total: 3 },
};
const BOOK_A: BookInfo = { name: 'A', path: '/books/a', book_id: 'a', open_warning: null };
const BOOK_B: BookInfo = { name: 'B', path: '/books/b', book_id: 'b', open_warning: null };

const applyStatus = vi.fn<(noteId: string, status: NoteStatus | null) => void>();
let flow: ReturnType<typeof useFinishTaskFlow>;
/** The follow-up on disk, or null; lookups by id answer from it. */
let savedFollowUp: NoteDto | null;

function Harness() {
  const currentFlow = useFinishTaskFlow({ applyStatus });
  useEffect(() => { flow = currentFlow; });
  return <>{currentFlow.finishTaskDialog}</>;
}

const sentRequests = () => vi.mocked(api.finishTaskWithFollowUp).mock.calls.map(([request]) => request);
const dialogNow = () => screen.getByRole('dialog', { name: 'Finish “Hang the swing”?' });
const press = (name: string) => act(async () => { fireEvent.click(within(dialogNow()).getByRole('button', { name })); });
const requestDone = (subject: FinishTaskSubject) => act(async () => { await flow.requestStatusChange(subject, 'done'); });

function followUpNote(id: string, trashed = false): NoteDto {
  return {
    id, title: 'Follow-up: Hang the swing', pin_locked: false,
    metadata: { lifecycle: { marked_for_deletion_at: trashed ? '2026-12-15T00:00:00Z' : null } },
  } as unknown as NoteDto;
}

/** Carries one of the two identical items; the follow-up saves, closing the task fails. */
async function finishAndFailToCloseTheTask() {
  render(<Harness />);
  await requestDone(SUBJECT);
  fireEvent.click(within(dialogNow()).getAllByRole('checkbox', { name: 'sand' })[0]);
  await press('Finish and create follow-up');
}

beforeEach(() => {
  savedFollowUp = null;
  vi.mocked(api.findUnfinishedFollowUp).mockReset().mockResolvedValue(null);
  useStore.setState({ book: BOOK_A });
  vi.mocked(api.resolveNoteLink).mockReset().mockImplementation(async () => savedFollowUp?.id ?? null);
  vi.mocked(api.getNote).mockReset().mockImplementation(async () => savedFollowUp!);
  vi.mocked(api.finishTaskWithFollowUp).mockReset()
    .mockImplementationOnce(async (request) => {
      savedFollowUp = followUpNote(`note-follow-up-${request.follow_up_ulid.toLowerCase()}`);
      throw new Error('the follow-up was saved, but the task could not be closed');
    })
    .mockImplementation(async () => ({ original: {}, follow_up: savedFollowUp ?? followUpNote('x') }) as FinishTaskWithFollowUpOutcome);
});

afterEach(() => {
  cleanup();
  forgetAllAttemptsForTests();
  useStore.setState({ book: null, editingNoteId: null });
  useToastStore.getState().dismissAllToasts();
  applyStatus.mockClear();
});

describe('resuming an unfinished follow-up', () => {
  it('says the follow-up is saved, fixes its items, and offers no plain Done', async () => {
    await finishAndFailToCloseTheTask();
    const dialog = dialogNow();
    expect(within(dialog).getByRole('alert').textContent).toContain('The task is still open');
    expect(dialog.textContent).toContain('The follow-up is already saved');
    expect(within(dialog).queryByRole('checkbox')).toBeNull();
    expect(within(dialog).queryByRole('button', { name: 'Finish only…' })).toBeNull();
    expect(dialog.textContent).toContain('1 copied · 1 left behind');
  });

  it('Keep active, then finishing again, even with every item ticked since, uses the same follow-up', async () => {
    await finishAndFailToCloseTheTask();
    await press('Keep active');
    expect(screen.queryByRole('dialog')).toBeNull();

    await requestDone(ALL_TICKED);
    expect(applyStatus).not.toHaveBeenCalled();
    expect(within(dialogNow()).queryByRole('alert')).toBeNull();
    await press('Finish with this follow-up');
    expect(screen.queryByRole('dialog')).toBeNull();

    const [first, resumed] = sentRequests();
    expect(resumed).toEqual(first);
    expect(resumed.carried_items).toEqual(['sand']);

    // Finished: the next Done is an ordinary one again.
    await requestDone(ALL_TICKED);
    expect(applyStatus).toHaveBeenCalledWith('task-1', 'done');
  });

  it('survives the view going away and resumes from "Finish with follow-up…" too', async () => {
    await finishAndFailToCloseTheTask();
    cleanup();
    render(<Harness />);
    await act(async () => { await flow.requestFinishWithFollowUp(SUBJECT); });
    expect(within(dialogNow()).getByRole('button', { name: 'Finish with this follow-up' })).toBeTruthy();
  });

  it('after a restart, resumes from what the saved follow-up records, linking it as it is now', async () => {
    const followUpId = 'note-follow-up-01jf0000000000000000000001';
    savedFollowUp = followUpNote(followUpId);
    vi.mocked(api.findUnfinishedFollowUp).mockResolvedValue({
      follow_up_id: followUpId, title: 'Second swing', categories: [], pin_locked: false,
      carried_items: ['sand'], new_items: ['oil the chain'],
    });
    vi.mocked(api.finishTaskWithFollowUp).mockReset()
      .mockResolvedValue({ original: {}, follow_up: savedFollowUp } as FinishTaskWithFollowUpOutcome);
    render(<Harness />);
    await requestDone(SUBJECT);
    expect(dialogNow().textContent).toContain('The follow-up is already saved');
    expect(dialogNow().textContent).toContain('oil the chain');
    await press('Finish with this follow-up');
    expect(sentRequests()).toEqual([expect.objectContaining({
      original_id: 'task-1', follow_up_ulid: '01jf0000000000000000000001', links_saved_follow_up_only: true,
    })]);
  });

  it('a failed look for an interrupted finish does not keep the task from being finished', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    vi.mocked(api.findUnfinishedFollowUp).mockRejectedValue(new Error('busy'));
    render(<Harness />);
    await requestDone(SUBJECT);
    expect(within(dialogNow()).getByRole('button', { name: 'Finish and create follow-up' })).toBeTruthy();
    warn.mockRestore();
  });

  it('opens the saved follow-up, where its items can be changed', async () => {
    await finishAndFailToCloseTheTask();
    await press('Open follow-up');
    expect(useStore.getState().editingNoteId).toBe(savedFollowUp!.id);
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('starts afresh with a new id once the follow-up is in the Trash', async () => {
    await finishAndFailToCloseTheTask();
    await press('Keep active');
    savedFollowUp = followUpNote(savedFollowUp!.id, true);

    await requestDone(SUBJECT);
    expect(within(dialogNow()).getAllByRole('checkbox')).toHaveLength(2);
    await press('Finish and create follow-up');
    const [first, second] = sentRequests();
    expect(second.follow_up_ulid).not.toBe(first.follow_up_ulid);
  });

  it('assumes it may be saved when that cannot be checked', async () => {
    vi.mocked(api.resolveNoteLink).mockRejectedValue(new Error('io error'));
    await finishAndFailToCloseTheTask();
    expect(dialogNow().textContent).toContain('may already be saved');
    expect(within(dialogNow()).queryByRole('button', { name: 'Open follow-up' })).toBeNull();
    await press('Finish with this follow-up');
    expect(sentRequests()[1].follow_up_ulid).toBe(sentRequests()[0].follow_up_ulid);
  });

  it('offers the choices again when a resumed attempt turns out to have saved nothing', async () => {
    await finishAndFailToCloseTheTask();
    savedFollowUp = null;
    vi.mocked(api.finishTaskWithFollowUp).mockRejectedValueOnce(new Error('disk full'));
    await press('Finish with this follow-up');
    expect(within(dialogNow()).getAllByRole('checkbox')).toHaveLength(2);
    await waitFor(() => expect(useToastStore.getState().queuedToasts.at(-1)?.kind).toBe('error'));
  });

  it('belongs to the book it was made in', async () => {
    await finishAndFailToCloseTheTask();
    await press('Keep active');
    act(() => useStore.setState({ book: BOOK_B }));
    await requestDone(ALL_TICKED);
    expect(applyStatus).toHaveBeenCalledWith('task-1', 'done');

    act(() => useStore.setState({ book: BOOK_A }));
    await requestDone(ALL_TICKED);
    expect(within(dialogNow()).getByRole('button', { name: 'Finish with this follow-up' })).toBeTruthy();
  });
});
