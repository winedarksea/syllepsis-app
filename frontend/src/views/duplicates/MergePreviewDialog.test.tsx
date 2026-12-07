import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { MergePreviewDialog } from './MergePreviewDialog';
import { useMergePreviewDraftStore } from './mergePreviewDraftStore';
import { unlockedNote } from '../../editor/editorTestFixtures';
import { answerConfirmDialog, renderConfirmDialogHost } from '../../components/confirmDialogTestHelpers';
import type { MergeCommitRequest, MergeDraft, MergeNotesRequest, MergeNotesResult } from '../../types';

const mocks = vi.hoisted(() => ({
  prepareMerge: vi.fn<(request: MergeNotesRequest) => Promise<MergeDraft>>(),
  commitMerge: vi.fn<(request: MergeCommitRequest) => Promise<MergeNotesResult>>(),
}));

vi.mock('../../lib/api', () => ({
  api: { prepareMerge: mocks.prepareMerge, commitMerge: mocks.commitMerge },
}));

vi.mock('../../components/Icon', () => ({
  Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span>,
}));

const REQUEST: MergeNotesRequest = { target_note_id: 'target', source_note_ids: ['source'] };
const NOTES = [
  unlockedNote({ id: 'target', title: 'Target note' }),
  unlockedNote({ id: 'source', title: 'Source note' }),
  unlockedNote({ id: 'follower', title: 'Follower note' }),
];

function mergeDraft(overrides: Partial<MergeDraft> = {}): MergeDraft {
  return {
    target_note_id: 'target',
    source_note_ids: ['source'],
    title: 'Target note',
    summary: 'merged summary',
    body: 'target text\n\n---\n\nsource text',
    categories: ['garden'],
    privacy: { flags: { hidden: false, exclude_from_search: false, exclude_from_publish: false }, lock: 'none', warnings: [] },
    base_content_hashes: { target: 'hash-t1', source: 'hash-s1' },
    successor_repoints: [],
    ...overrides,
  };
}

function mergeResult(overrides: Partial<MergeNotesResult> = {}): MergeNotesResult {
  return {
    note: unlockedNote({ id: 'target', title: 'Target note', body: 'merged' }),
    privacy: mergeDraft().privacy,
    trashed_source_note_ids: ['source'],
    repositioned_note_ids: [],
    follow_through_warnings: [],
    ...overrides,
  };
}

function renderPreview(props: Partial<Parameters<typeof MergePreviewDialog>[0]> = {}) {
  const onCommitted = vi.fn();
  const onClose = vi.fn();
  render(
    <MergePreviewDialog request={REQUEST} notes={NOTES} onCommitted={onCommitted} onClose={onClose} {...props} />,
  );
  return { onCommitted, onClose };
}

async function bodyEditor(): Promise<HTMLTextAreaElement> {
  return (await screen.findByLabelText('Merged body')) as HTMLTextAreaElement;
}

beforeEach(() => {
  renderConfirmDialogHost();
  mocks.prepareMerge.mockResolvedValue(mergeDraft());
  mocks.commitMerge.mockResolvedValue(mergeResult());
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  mocks.prepareMerge.mockReset();
  mocks.commitMerge.mockReset();
  useMergePreviewDraftStore.setState({ pendingByTargetId: {} });
});

describe('MergePreviewDialog', () => {
  it('shows the proposal, inherited privacy, trashed sources and moved notes before commit', async () => {
    mocks.prepareMerge.mockResolvedValue(mergeDraft({
      privacy: {
        flags: { hidden: true, exclude_from_search: false, exclude_from_publish: false },
        lock: 'none',
        warnings: [{
          protection: 'hidden', source_note_id: 'source', source_title: 'Source note',
          via_category: 'diary', message: "Hidden, from 'Source note' via category 'diary'",
        }],
      },
      successor_repoints: [
        {
          note_id: 'follower', note_title: 'Follower note', title_withheld: false, hidden_by_categories: [],
          source_note_id: 'source', new_prior: { note: 'target' },
        },
        {
          note_id: 'private-follower', note_title: '', title_withheld: true, hidden_by_categories: ['diary'],
          source_note_id: 'source', new_prior: { note: 'target' },
        },
        {
          note_id: 'locked-follower', note_title: '', title_withheld: true, hidden_by_categories: [],
          source_note_id: 'source', new_prior: { note: 'target' },
        },
      ],
    }));
    renderPreview();

    expect((await bodyEditor()).value).toBe('target text\n\n---\n\nsource text');
    expect(mocks.prepareMerge).toHaveBeenCalledWith(REQUEST);
    expect(screen.getByText("Hidden, from 'Source note' via category 'diary'")).toBeTruthy();
    expect(screen.getByLabelText('Notes moved to the trash').textContent).toContain('Source note');
    const moved = screen.getByLabelText('Notes that move').textContent ?? '';
    expect(moved).toMatch(/Follower note.*after “Target note”/);
    expect(moved).toContain('A note hidden by category diary follows');
    expect(moved).toContain('A hidden note follows');
    expect(moved).not.toContain('private-follower');
  });

  it('commits the edited text with the draft hashes and closes', async () => {
    const { onCommitted, onClose } = renderPreview();
    fireEvent.change(await bodyEditor(), { target: { value: 'my unified text' } });
    fireEvent.change(screen.getByLabelText('Merged title'), { target: { value: 'Unified' } });
    fireEvent.click(screen.getByRole('button', { name: 'Commit merge' }));

    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
    expect(mocks.commitMerge).toHaveBeenCalledWith({
      target_note_id: 'target',
      source_note_ids: ['source'],
      title: 'Unified',
      summary: 'merged summary',
      body: 'my unified text',
      categories: ['garden'],
      base_content_hashes: { target: 'hash-t1', source: 'hash-s1' },
    });
    expect(onCommitted).toHaveBeenCalledWith(mergeResult());
  });

  it('keeps edited fields on a conflict, shows each fresh proposal, and requires keep-mine before re-commit', async () => {
    const freshDraft = mergeDraft({
      title: 'Target note, renamed elsewhere',
      body: 'target text\n\n---\n\nsource text, revised elsewhere',
      base_content_hashes: { target: 'hash-t1', source: 'hash-s2' },
    });
    const { onCommitted, onClose } = renderPreview();
    fireEvent.change(await bodyEditor(), { target: { value: 'my careful edit' } });
    fireEvent.change(screen.getByLabelText('Merged title'), { target: { value: 'My title' } });
    mocks.prepareMerge.mockResolvedValue(freshDraft);
    mocks.commitMerge.mockRejectedValueOnce("conflict: 'Source note' changed after the merge preview was made");
    fireEvent.click(screen.getByRole('button', { name: 'Commit merge' }));

    const notice = await screen.findByRole('status', { name: 'Merge conflict' });
    expect(notice.textContent).toContain('Changed: Source note.');
    const freshBody = screen.getByLabelText(/New proposed body/) as HTMLTextAreaElement;
    expect(freshBody.value).toBe('target text\n\n---\n\nsource text, revised elsewhere');
    expect(freshBody.readOnly).toBe(true);
    expect((screen.getByLabelText(/New proposed title/) as HTMLTextAreaElement).value).toBe('Target note, renamed elsewhere');
    expect(screen.queryByLabelText(/New proposed summary/)).toBeNull();
    expect((await bodyEditor()).value).toBe('my careful edit');
    expect((screen.getByLabelText('Merged title') as HTMLInputElement).value).toBe('My title');
    expect(onCommitted).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();

    const commitButton = screen.getByRole('button', { name: 'Commit merge' }) as HTMLButtonElement;
    expect(commitButton.disabled).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: 'Keep my body' }));
    expect(commitButton.disabled).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: 'Keep my title' }));
    expect(commitButton.disabled).toBe(false);

    fireEvent.click(commitButton);
    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
    expect(mocks.commitMerge).toHaveBeenLastCalledWith(expect.objectContaining({
      title: 'My title',
      body: 'my careful edit',
      base_content_hashes: { target: 'hash-t1', source: 'hash-s2' },
    }));
  });

  it('adopts the fresh proposal on a conflict when the body was not edited', async () => {
    renderPreview();
    await bodyEditor();
    mocks.prepareMerge.mockResolvedValue(mergeDraft({ body: 'fresh proposal', base_content_hashes: { target: 'hash-t2', source: 'hash-s1' } }));
    mocks.commitMerge.mockRejectedValueOnce('conflict: changed');
    fireEvent.click(screen.getByRole('button', { name: 'Commit merge' }));

    await screen.findByRole('status', { name: 'Merge conflict' });
    expect((await bodyEditor()).value).toBe('fresh proposal');
  });

  it('keeps the edit and shows the error when core refuses for another reason', async () => {
    const { onClose } = renderPreview();
    fireEvent.change(await bodyEditor(), { target: { value: 'still mine' } });
    mocks.commitMerge.mockRejectedValueOnce('locked: target has a lifecycle lock');
    fireEvent.click(screen.getByRole('button', { name: 'Commit merge' }));

    expect((await screen.findByRole('alert')).textContent).toMatch(/lifecycle lock/);
    expect((await bodyEditor()).value).toBe('still mine');
    expect(mocks.prepareMerge).toHaveBeenCalledTimes(1);
    expect(onClose).not.toHaveBeenCalled();
  });

  it('stays open to show follow-through warnings after a successful commit', async () => {
    mocks.commitMerge.mockResolvedValue(mergeResult({ follow_through_warnings: ["'Source note' could not be moved to the trash"] }));
    const { onCommitted, onClose } = renderPreview();
    await bodyEditor();
    fireEvent.click(screen.getByRole('button', { name: 'Commit merge' }));

    expect((await screen.findByLabelText('Follow-through warnings')).textContent).toContain('could not be moved');
    expect(onCommitted).toHaveBeenCalledTimes(1);
    expect(onClose).not.toHaveBeenCalled();
  });

  it('offers Re-prepare when core asks for the merge to be prepared again, keeping the edit', async () => {
    renderPreview();
    fireEvent.change(await bodyEditor(), { target: { value: 'kept through re-prepare' } });
    mocks.commitMerge.mockRejectedValueOnce("invalid book: the merge preview does not include 'X'; prepare the merge again");
    fireEvent.click(screen.getByRole('button', { name: 'Commit merge' }));
    mocks.prepareMerge.mockResolvedValue(mergeDraft({ base_content_hashes: { target: 'hash-t1', source: 'hash-s1', extra: 'hash-x' } }));

    fireEvent.click(await screen.findByRole('button', { name: 'Re-prepare' }));
    await screen.findByRole('status', { name: 'Merge conflict' });
    expect(mocks.prepareMerge).toHaveBeenCalledTimes(2);
    expect((await bodyEditor()).value).toBe('kept through re-prepare');
    expect(screen.queryByRole('button', { name: 'Re-prepare' })).toBeNull();
  });

  it('can be cancelled while the draft is still loading, ignoring the late result', async () => {
    let resolvePrepare: (draft: MergeDraft) => void = () => {};
    mocks.prepareMerge.mockReturnValue(new Promise((resolve) => { resolvePrepare = resolve; }));
    const { onClose } = renderPreview();
    const cancel = screen.getByRole('button', { name: 'Cancel' }) as HTMLButtonElement;
    expect(cancel.disabled).toBe(false);
    fireEvent.click(cancel);
    expect(onClose).toHaveBeenCalledTimes(1);
    cleanup();
    resolvePrepare(mergeDraft());
    await Promise.resolve();
    expect(useMergePreviewDraftStore.getState().pendingByTargetId).toEqual({});
  });

  it('is a real modal: background inert, Escape asks before discarding edits', async () => {
    const { onClose } = renderPreview();
    fireEvent.change(await bodyEditor(), { target: { value: 'edited' } });
    const dialog = screen.getByRole('dialog', { name: 'Merge preview' });
    const background = [...document.body.children].filter((child) => !child.contains(dialog));
    expect(background.length).toBeGreaterThan(0);
    for (const element of background) expect(element.hasAttribute('inert')).toBe(true);

    fireEvent.keyDown(dialog, { key: 'Escape' });
    expect(await answerConfirmDialog(false)).toBe('Discard your edits to the merged text?');
    expect(onClose).not.toHaveBeenCalled();

    fireEvent.keyDown(screen.getByLabelText('Merged body'), { key: 'Escape' });
    await answerConfirmDialog(true);
    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
  });

  it('restores edits after being unmounted by navigation, and forgets them on commit', async () => {
    renderPreview();
    fireEvent.change(await bodyEditor(), { target: { value: 'typed before navigating away' } });
    cleanup();

    const { onClose } = renderPreview();
    expect((await bodyEditor()).value).toBe('typed before navigating away');
    expect(screen.getByText('Restored your unfinished merge edits.')).toBeTruthy();
    expect(mocks.prepareMerge).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole('button', { name: 'Commit merge' }));
    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
    expect(useMergePreviewDraftStore.getState().pendingByTargetId).toEqual({});
  });

  it('asks before closing over edits', async () => {
    const { onClose } = renderPreview();
    fireEvent.change(await bodyEditor(), { target: { value: 'edited' } });
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));

    await answerConfirmDialog(false);
    expect(onClose).not.toHaveBeenCalled();
  });

  it('lets a body action replace the edited body', async () => {
    renderPreview({
      renderBodyActions: ({ replaceEditedBody, busy }) => (
        <button type="button" disabled={busy} onClick={() => replaceEditedBody('drafted body')}>Fill</button>
      ),
    });
    await bodyEditor();
    fireEvent.click(screen.getByRole('button', { name: 'Fill' }));
    expect((await bodyEditor()).value).toBe('drafted body');
  });
});
