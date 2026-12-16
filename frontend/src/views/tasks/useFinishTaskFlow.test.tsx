// The shared finish flow: plain Done stays one click, Done with unchecked items asks first, and a
// retry after a failure resends the same follow-up id (so the backend never makes a second one).

import { useEffect } from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../../lib/api';
import { useStore } from '../../lib/store';
import { useToastStore } from '../../lib/toastStore';
import type { FinishTaskWithFollowUpOutcome, NoteDto, NoteStatus } from '../../types';
import { forgetAllAttemptsForTests } from './finishTaskAttempts';
import { useFinishTaskFlow, type FinishTaskSubject } from './useFinishTaskFlow';

vi.mock('@tauri-apps/api/app', () => ({ onBackButtonPress: vi.fn() }));
vi.mock('../../lib/api', () => ({
  api: { getNote: vi.fn(), finishTaskWithFollowUp: vi.fn(), resolveNoteLink: vi.fn() },
}));

const TASK_BODY = '- [x] measure\n- [ ] buy rope\n- [/] tie knots\n';
const SUBJECT: FinishTaskSubject = { noteId: 'task-1', title: 'Hang the swing', categories: ['garden'] };
const DIALOG_NAME = 'Finish “Hang the swing”?';

const applyStatus = vi.fn<(noteId: string, status: NoteStatus | null) => void>();
const onFinishedWithFollowUp = vi.fn<(outcome: FinishTaskWithFollowUpOutcome) => void>();
let requestStatusChange: ReturnType<typeof useFinishTaskFlow>['requestStatusChange'];
let requestFinishWithFollowUp: ReturnType<typeof useFinishTaskFlow>['requestFinishWithFollowUp'];

function Harness() {
  const flow = useFinishTaskFlow({ applyStatus, onFinishedWithFollowUp });
  useEffect(() => {
    requestStatusChange = flow.requestStatusChange;
    requestFinishWithFollowUp = flow.requestFinishWithFollowUp;
  });
  return <>{flow.finishTaskDialog}</>;
}

function outcome(): FinishTaskWithFollowUpOutcome {
  return {
    original: { id: 'task-1', title: 'Hang the swing' } as NoteDto,
    follow_up: { id: 'note-follow-up-01jf0000000000000000000001', title: 'Follow-up: Hang the swing' } as NoteDto,
    reused_existing_follow_up: false,
  };
}

async function openDialogFor(subject: FinishTaskSubject) {
  render(<Harness />);
  await act(async () => { await requestStatusChange(subject, 'done'); });
  return screen.getByRole('dialog', { name: DIALOG_NAME });
}

const sentRequests = () => vi.mocked(api.finishTaskWithFollowUp).mock.calls.map(([request]) => request);

beforeEach(() => {
  vi.mocked(api.finishTaskWithFollowUp).mockReset();
  vi.mocked(api.resolveNoteLink).mockReset().mockResolvedValue(null);
  vi.mocked(api.getNote).mockResolvedValue({ id: 'task-1', body: TASK_BODY, pin_locked: false } as NoteDto);
});

afterEach(() => {
  cleanup();
  forgetAllAttemptsForTests();
  useStore.setState({ categories: [] });
  vi.clearAllMocks();
  useToastStore.getState().dismissAllToasts();
});

describe('useFinishTaskFlow', () => {
  it('applies other statuses, and Done on a fully checked task, without asking', async () => {
    render(<Harness />);
    await act(async () => { await requestStatusChange(SUBJECT, 'active'); });
    await act(async () => { await requestStatusChange({ ...SUBJECT, checklistProgress: { done: 2, total: 2 } }, 'done'); });
    await act(async () => { await requestStatusChange({ ...SUBJECT, bodyMarkdown: 'no checklist' }, 'done'); });
    await act(async () => { await requestStatusChange({ ...SUBJECT, bodyMarkdown: null }, 'done'); });

    expect(applyStatus.mock.calls).toEqual([['task-1', 'active'], ['task-1', 'done'], ['task-1', 'done'], ['task-1', 'done']]);
    expect(api.getNote).not.toHaveBeenCalled();
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('reads the stored body when none is given and offers its unchecked items', async () => {
    const dialog = await openDialogFor(SUBJECT);
    expect(api.getNote).toHaveBeenCalledWith('task-1');
    expect(within(dialog).getAllByRole('checkbox').map((box) => (box as HTMLInputElement).checked)).toEqual([true, true]);
    expect(within(dialog).getByRole('checkbox', { name: 'buy rope' })).toBeTruthy();
    expect(within(dialog).getByRole('checkbox', { name: 'tie knots' })).toBeTruthy();
  });

  it('Keep active writes nothing; Finish only names what stays unchecked, then applies plain Done', async () => {
    let dialog = await openDialogFor({ ...SUBJECT, bodyMarkdown: TASK_BODY });
    fireEvent.click(within(dialog).getByRole('button', { name: 'Keep active' }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(applyStatus).not.toHaveBeenCalled();

    await act(async () => { await requestStatusChange({ ...SUBJECT, bodyMarkdown: TASK_BODY }, 'done'); });
    dialog = screen.getByRole('dialog', { name: DIALOG_NAME });
    fireEvent.click(within(dialog).getByRole('button', { name: 'Finish only…' }));
    const confirmation = screen.getByRole('dialog', { name: 'Finish “Hang the swing” only?' });
    expect(within(confirmation).getAllByRole('listitem').map((item) => item.textContent)).toEqual(['buy rope', 'tie knots']);
    expect(applyStatus).not.toHaveBeenCalled();
    fireEvent.click(within(confirmation).getByRole('button', { name: 'Mark done' }));
    expect(applyStatus).toHaveBeenCalledWith('task-1', 'done');
    expect(api.finishTaskWithFollowUp).not.toHaveBeenCalled();
  });

  it('when nothing was saved, keeps the dialog with its choices open and retries with the same id', async () => {
    vi.mocked(api.finishTaskWithFollowUp)
      .mockRejectedValueOnce(new Error('disk full'))
      .mockResolvedValueOnce(outcome());
    const dialog = await openDialogFor({ ...SUBJECT, bodyMarkdown: TASK_BODY });
    fireEvent.click(within(dialog).getByRole('checkbox', { name: 'tie knots' }));
    fireEvent.change(within(dialog).getByLabelText('New work'), { target: { value: 'oil the chain\n\n' } });
    const outcomeText = within(dialog).getByRole('region', { name: 'What will change' }).textContent ?? '';
    expect(within(dialog).getByRole('status').textContent).toBe('New task · 1 copied + 1 new · 1 left behind');
    expect(outcomeText).toContain('Left behind: tie knots');

    fireEvent.click(within(dialog).getByRole('button', { name: 'Finish and create follow-up' }));
    await within(dialog).findByRole('alert');
    expect(dialog.textContent).toContain('No follow-up was saved');
    expect(onFinishedWithFollowUp).not.toHaveBeenCalled();
    expect(within(dialog).getByRole('checkbox', { name: 'buy rope' }).matches(':disabled')).toBe(false);
    expect((within(dialog).getByRole('button', { name: 'Finish only…' }) as HTMLButtonElement).disabled).toBe(false);

    fireEvent.click(within(dialog).getByRole('button', { name: 'Finish and create follow-up' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());

    const [firstRequest, retryRequest] = sentRequests();
    expect(retryRequest.follow_up_ulid).toBe(firstRequest.follow_up_ulid);
    expect(firstRequest).toMatchObject({
      original_id: 'task-1',
      follow_up_title: 'Follow-up: Hang the swing',
      carried_items: ['buy rope'],
      new_items: ['oil the chain'],
      categories: ['garden'],
    });
    expect(onFinishedWithFollowUp).toHaveBeenCalledWith(outcome());
    await waitFor(() => expect(useToastStore.getState().queuedToasts.at(-1)?.action?.label).toBe('Open follow-up'));
  });

  it('Enter in the follow-up title does not finish the task', async () => {
    const dialog = await openDialogFor({ ...SUBJECT, bodyMarkdown: TASK_BODY });
    const titleInput = within(dialog).getByLabelText('Follow-up title');
    const enter = new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true });
    act(() => { titleInput.dispatchEvent(enter); });
    expect(enter.defaultPrevented).toBe(true);
    expect(api.finishTaskWithFollowUp).not.toHaveBeenCalled();
  });

  it('previews only categories lists may show, but the follow-up inherits them all', async () => {
    useStore.setState({ categories: [
      { name: 'garden', long_name: 'Garden', heading_level: 1, hidden_in_lists: false },
      { name: 'secret', long_name: 'Secret', heading_level: 1, hidden_in_lists: true },
    ] });
    vi.mocked(api.finishTaskWithFollowUp).mockResolvedValueOnce(outcome());
    const dialog = await openDialogFor({ ...SUBJECT, categories: ['garden', 'secret'], bodyMarkdown: TASK_BODY });
    const preview = within(dialog).getByRole('region', { name: 'What will change' }).textContent ?? '';
    expect(preview).toContain('#garden');
    expect(preview).not.toContain('secret');
    expect(preview).toContain('hidden categories');

    fireEvent.click(within(dialog).getByRole('button', { name: 'Finish and create follow-up' }));
    await waitFor(() => expect(api.finishTaskWithFollowUp).toHaveBeenCalled());
    expect(vi.mocked(api.finishTaskWithFollowUp).mock.calls[0][0].categories).toEqual(['garden', 'secret']);
  });

  it('says so when only hidden categories apply, and when they hide the new follow-up', async () => {
    useStore.setState({ categories: [{ name: 'secret', long_name: 'Secret', heading_level: 1, hidden_in_lists: true }] });
    vi.mocked(api.finishTaskWithFollowUp).mockResolvedValueOnce(outcome());
    vi.mocked(api.getNote).mockResolvedValue({ ...outcome().follow_up, hidden_by_categories: ['secret'] });
    const dialog = await openDialogFor({ ...SUBJECT, categories: ['secret'], bodyMarkdown: TASK_BODY });
    const preview = within(dialog).getByRole('region', { name: 'What will change' }).textContent ?? '';
    expect(preview).toContain('keeps this task’s hidden categories');

    fireEvent.click(within(dialog).getByRole('button', { name: 'Finish and create follow-up' }));
    await waitFor(() => expect(useToastStore.getState().queuedToasts.at(-1)?.message).toContain('hides it from lists'));
    expect(useToastStore.getState().queuedToasts.at(-1)?.message).not.toContain('secret');
  });

  it('masks cloze answers and comments on screen but sends the items as written', async () => {
    vi.mocked(api.finishTaskWithFollowUp).mockResolvedValueOnce(outcome());
    const dialog = await openDialogFor({ ...SUBJECT, bodyMarkdown: '- [ ] buy ||blue|| rope %%cheap%%\n' });
    expect(dialog.textContent).not.toMatch(/blue|cheap/);
    fireEvent.click(within(dialog).getByRole('button', { name: 'Finish and create follow-up' }));
    await waitFor(() => expect(sentRequests()[0].carried_items).toEqual(['buy ||blue|| rope %%cheap%%']));
  });

  it('treats a PIN-locked task as a plain Done even when it is unlocked', async () => {
    vi.mocked(api.getNote).mockResolvedValueOnce({ id: 'task-1', body: TASK_BODY, pin_locked: true, unlocked: true } as NoteDto);
    render(<Harness />);
    await act(async () => { await requestStatusChange(SUBJECT, 'done'); });
    expect(applyStatus).toHaveBeenCalledWith('task-1', 'done');
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('cannot finish with a follow-up that would be empty', async () => {
    const dialog = await openDialogFor({ ...SUBJECT, bodyMarkdown: TASK_BODY });
    for (const item of ['buy rope', 'tie knots']) fireEvent.click(within(dialog).getByRole('checkbox', { name: item }));
    expect((within(dialog).getByRole('button', { name: 'Finish and create follow-up' }) as HTMLButtonElement).disabled).toBe(true);
  });

  it('does not change the status when the body cannot be read', async () => {
    vi.mocked(api.getNote).mockRejectedValueOnce(new Error('gone'));
    render(<Harness />);
    await act(async () => { await requestStatusChange(SUBJECT, 'done'); });
    expect(applyStatus).not.toHaveBeenCalled();
    expect(useToastStore.getState().queuedToasts.at(-1)?.kind).toBe('error');
  });

  it('summarizes one of two identical items carried, one left behind, and new work', async () => {
    vi.mocked(api.finishTaskWithFollowUp).mockResolvedValueOnce(outcome());
    const dialog = await openDialogFor({ ...SUBJECT, bodyMarkdown: '- [x] measure\n- [ ] sand\n- [ ] sand\n' });
    fireEvent.click(within(dialog).getAllByRole('checkbox', { name: 'sand' })[0]);
    fireEvent.change(within(dialog).getByLabelText('New work'), { target: { value: 'oil the chain' } });
    expect(within(dialog).getByText('1 completed · 2 unchecked')).toBeTruthy();
    expect(within(dialog).getByText('New task · 1 copied + 1 new · 1 left behind')).toBeTruthy();

    fireEvent.click(within(dialog).getByRole('button', { name: 'Finish and create follow-up' }));
    await waitFor(() => expect(api.finishTaskWithFollowUp).toHaveBeenCalledWith(
      expect.objectContaining({ carried_items: ['sand'], new_items: ['oil the chain'] }),
    ));
  });

  it('gives a fully checked task a follow-up with only new work, retrying with the same id', async () => {
    vi.mocked(api.finishTaskWithFollowUp).mockRejectedValueOnce(new Error('disk full')).mockResolvedValueOnce(outcome());
    render(<Harness />);
    await act(async () => { await requestFinishWithFollowUp({ ...SUBJECT, bodyMarkdown: '- [x] measure\n' }); });
    const dialog = screen.getByRole('dialog', { name: DIALOG_NAME });
    expect(within(dialog).queryByRole('checkbox')).toBeNull();
    const finishButton = within(dialog).getByRole('button', { name: 'Finish and create follow-up' }) as HTMLButtonElement;
    expect(finishButton.disabled).toBe(true);
    fireEvent.change(within(dialog).getByLabelText('New work'), { target: { value: 'oil the chain' } });
    fireEvent.click(finishButton);
    await within(dialog).findByRole('alert');
    fireEvent.click(finishButton);
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());

    const [first, retry] = vi.mocked(api.finishTaskWithFollowUp).mock.calls.map(([request]) => request);
    expect(first).toMatchObject({ carried_items: [], new_items: ['oil the chain'] });
    expect(retry).toEqual(first);
  });

  it('an already done task is not offered "mark done" again', async () => {
    render(<Harness />);
    await act(async () => { await requestFinishWithFollowUp({ ...SUBJECT, alreadyDone: true, bodyMarkdown: TASK_BODY }); });
    const dialog = screen.getByRole('dialog', { name: 'Add a follow-up to “Hang the swing”' });
    expect(within(dialog).queryByRole('button', { name: /Finish only/ })).toBeNull();
    expect(within(dialog).getByRole('button', { name: 'Create follow-up' })).toBeTruthy();
  });

  it('explains that a locked task cannot get a follow-up', async () => {
    render(<Harness />);
    await act(async () => { await requestFinishWithFollowUp({ ...SUBJECT, bodyMarkdown: null }); });
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(useToastStore.getState().queuedToasts.at(-1)?.message).toContain('locked');
  });
});
