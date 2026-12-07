import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { MergePreviewDialog } from './MergePreviewDialog';
import { unlockedNote } from '../../editor/editorTestFixtures';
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
  mocks.prepareMerge.mockResolvedValue(mergeDraft());
  mocks.commitMerge.mockResolvedValue(mergeResult());
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  mocks.prepareMerge.mockReset();
  mocks.commitMerge.mockReset();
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
      successor_repoints: [{
        note_id: 'follower', note_title: 'Follower note', source_note_id: 'source', new_prior: { note: 'target' },
      }],
    }));
    renderPreview();

    expect((await bodyEditor()).value).toBe('target text\n\n---\n\nsource text');
    expect(mocks.prepareMerge).toHaveBeenCalledWith(REQUEST);
    expect(screen.getByText("Hidden, from 'Source note' via category 'diary'")).toBeTruthy();
    expect(screen.getByLabelText('Notes moved to the trash').textContent).toContain('Source note');
    expect(screen.getByLabelText('Notes that move').textContent).toMatch(/Follower note.*after “Target note”/);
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

  it('keeps the edited body on a conflict, re-prepares, and shows what changed', async () => {
    const freshDraft = mergeDraft({
      body: 'target text\n\n---\n\nsource text, revised elsewhere',
      base_content_hashes: { target: 'hash-t1', source: 'hash-s2' },
    });
    const { onCommitted, onClose } = renderPreview();
    fireEvent.change(await bodyEditor(), { target: { value: 'my careful edit' } });
    mocks.prepareMerge.mockResolvedValue(freshDraft);
    mocks.commitMerge.mockRejectedValueOnce("conflict: 'Source note' changed after the merge preview was made");
    fireEvent.click(screen.getByRole('button', { name: 'Commit merge' }));

    const notice = await screen.findByRole('status', { name: 'Merge conflict' });
    expect(notice.textContent).toContain('Changed: Source note.');
    const freshProposal = screen.getByLabelText(/New proposed body/) as HTMLTextAreaElement;
    expect(freshProposal.value).toBe('target text\n\n---\n\nsource text, revised elsewhere');
    expect(freshProposal.readOnly).toBe(true);
    expect((await bodyEditor()).value).toBe('my careful edit');
    expect(onCommitted).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole('button', { name: 'Commit merge' }));
    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
    expect(mocks.commitMerge).toHaveBeenLastCalledWith(expect.objectContaining({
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

  it('asks before closing over edits', async () => {
    const confirm = vi.spyOn(window, 'confirm').mockReturnValue(false);
    const { onClose } = renderPreview();
    fireEvent.change(await bodyEditor(), { target: { value: 'edited' } });
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));

    expect(confirm).toHaveBeenCalled();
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
