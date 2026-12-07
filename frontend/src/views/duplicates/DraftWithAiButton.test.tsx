import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  DraftWithAiButton, MERGE_UNIFY_POLL_INTERVAL_MS, REPLACE_EDITED_BODY_MESSAGE, RESTORE_OVER_EDITS_MESSAGE,
} from './DraftWithAiButton';
import { answerConfirmDialog, queryConfirmDialog, renderConfirmDialogHost } from '../../components/confirmDialogTestHelpers';
import type { LlmRouteStatus, MergeDraft, MergeUnifyJobRequest, MergeUnifyJobResult } from '../../types';

const mocks = vi.hoisted(() => ({
  llmRouteStatuses: vi.fn<() => Promise<LlmRouteStatus[]>>(),
  enqueueMergeUnifyJob: vi.fn<(request: MergeUnifyJobRequest) => Promise<MergeUnifyJobResult>>(),
  getMergeUnifyJob: vi.fn<(jobId: string) => Promise<MergeUnifyJobResult | null>>(),
  discardMergeUnifyJob: vi.fn<(jobId: string) => Promise<void>>(),
}));

vi.mock('../../lib/api', () => ({ api: mocks }));

const PROPOSED_BODY = 'target text\n\n---\n\nsource text';
const AI_BODY = 'One unified body.';

const DRAFT: MergeDraft = {
  target_note_id: 'target',
  source_note_ids: ['source'],
  title: 'Target note',
  summary: '',
  body: PROPOSED_BODY,
  categories: [],
  privacy: { flags: { hidden: false, exclude_from_search: false, exclude_from_publish: false }, lock: 'none', warnings: [] },
  base_content_hashes: {},
  successor_repoints: [],
};

function job(overrides: Partial<MergeUnifyJobResult> = {}): MergeUnifyJobResult {
  return {
    job_id: 'job-1',
    target_note_id: 'target',
    source_note_ids: ['source'],
    status: 'complete',
    draft_body: AI_BODY,
    truncated: false,
    error: null,
    ...overrides,
  };
}

function unifyRoute(available: boolean): LlmRouteStatus {
  return { task: 'unify', provider: 'local', model: 'bundled', execution_mode: 'local', available };
}

/** Holds the edited body the way the merge preview does. */
function Harness({ initialBody = PROPOSED_BODY, busy = false }: { initialBody?: string; busy?: boolean }) {
  const [editedBody, setEditedBody] = useState(initialBody);
  return (
    <>
      <DraftWithAiButton controls={{ draft: DRAFT, editedBody, replaceEditedBody: setEditedBody, busy }} />
      <textarea aria-label="Merged body" value={editedBody} onChange={(event) => setEditedBody(event.target.value)} />
    </>
  );
}

function bodyText(): string {
  return (screen.getByLabelText('Merged body') as HTMLTextAreaElement).value;
}

beforeEach(() => {
  mocks.llmRouteStatuses.mockResolvedValue([unifyRoute(true)]);
  mocks.enqueueMergeUnifyJob.mockResolvedValue(job());
  mocks.getMergeUnifyJob.mockResolvedValue(job());
  mocks.discardMergeUnifyJob.mockResolvedValue(undefined);
  renderConfirmDialogHost();
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.restoreAllMocks();
  Object.values(mocks).forEach((mock) => mock.mockReset());
});

describe('DraftWithAiButton', () => {
  it('fills an unedited body with the draft, forgets the job, and can restore the proposal', async () => {
    render(<Harness />);

    fireEvent.click(screen.getByRole('button', { name: 'Draft with AI' }));

    await waitFor(() => expect(bodyText()).toBe(AI_BODY));
    expect(mocks.enqueueMergeUnifyJob).toHaveBeenCalledWith({ target_note_id: 'target', source_note_ids: ['source'] });
    expect(queryConfirmDialog()).toBeNull();
    expect(mocks.discardMergeUnifyJob).toHaveBeenCalledWith('job-1');

    fireEvent.click(screen.getByRole('button', { name: 'Restore previous body' }));
    await waitFor(() => expect(bodyText()).toBe(PROPOSED_BODY));
  });

  it('asks before replacing an edited body and keeps the edits when declined', async () => {
    render(<Harness initialBody="my careful edits" />);

    fireEvent.click(screen.getByRole('button', { name: 'Draft with AI' }));

    expect(await answerConfirmDialog(false)).toBe(REPLACE_EDITED_BODY_MESSAGE);
    await screen.findByText('AI draft discarded; your text was kept.');
    expect(bodyText()).toBe('my careful edits');
  });

  it('keeps the replaced edits one click away when the user accepts the draft', async () => {
    render(<Harness initialBody="my careful edits" />);

    fireEvent.click(screen.getByRole('button', { name: 'Draft with AI' }));

    await answerConfirmDialog(true);
    await waitFor(() => expect(bodyText()).toBe(AI_BODY));
    fireEvent.click(screen.getByRole('button', { name: 'Restore previous body' }));
    await waitFor(() => expect(bodyText()).toBe('my careful edits'));
  });

  it('asks before restoring over edits made after the draft, and keeps them when declined', async () => {
    render(<Harness />);
    fireEvent.click(screen.getByRole('button', { name: 'Draft with AI' }));
    await waitFor(() => expect(bodyText()).toBe(AI_BODY));
    fireEvent.change(screen.getByLabelText('Merged body'), { target: { value: `${AI_BODY} plus my fix` } });

    fireEvent.click(screen.getByRole('button', { name: 'Restore previous body' }));

    expect(await answerConfirmDialog(false)).toBe(RESTORE_OVER_EDITS_MESSAGE);
    expect(bodyText()).toBe(`${AI_BODY} plus my fix`);
    fireEvent.click(screen.getByRole('button', { name: 'Restore previous body' }));
    await answerConfirmDialog(true);
    await waitFor(() => expect(bodyText()).toBe(PROPOSED_BODY));
  });

  it('checks the body as it is when the draft lands, not when it was requested', async () => {
    vi.useFakeTimers();
    mocks.enqueueMergeUnifyJob.mockResolvedValue(job({ status: 'running', draft_body: null }));
    render(<Harness />);

    fireEvent.click(screen.getByRole('button', { name: 'Draft with AI' }));
    await act(async () => { await Promise.resolve(); });
    fireEvent.change(screen.getByLabelText('Merged body'), { target: { value: 'typed while drafting' } });
    await act(async () => { await vi.advanceTimersByTimeAsync(MERGE_UNIFY_POLL_INTERVAL_MS); });

    expect(queryConfirmDialog()).not.toBeNull();
    // The dialog helper polls with real timers.
    vi.useRealTimers();
    await answerConfirmDialog(false);
    expect(bodyText()).toBe('typed while drafting');
  });

  it('cancelling discards the job and ignores its late draft', async () => {
    vi.useFakeTimers();
    mocks.enqueueMergeUnifyJob.mockResolvedValue(job({ status: 'queued', draft_body: null }));
    render(<Harness />);

    fireEvent.click(screen.getByRole('button', { name: 'Draft with AI' }));
    await act(async () => { await Promise.resolve(); });
    fireEvent.click(screen.getByRole('button', { name: 'Cancel draft' }));
    await act(async () => { await vi.advanceTimersByTimeAsync(MERGE_UNIFY_POLL_INTERVAL_MS * 2); });

    expect(mocks.discardMergeUnifyJob).toHaveBeenCalledWith('job-1');
    expect(mocks.getMergeUnifyJob).not.toHaveBeenCalled();
    expect(bodyText()).toBe(PROPOSED_BODY);
  });

  it('shows a failed job’s error and leaves the body alone', async () => {
    mocks.enqueueMergeUnifyJob.mockResolvedValue(job({ status: 'failed', draft_body: null, error: 'note is PIN-locked' }));
    render(<Harness />);

    fireEvent.click(screen.getByRole('button', { name: 'Draft with AI' }));

    expect((await screen.findByRole('alert')).textContent).toContain('note is PIN-locked');
    expect(bodyText()).toBe(PROPOSED_BODY);
  });

  it('closing the preview mid-draft discards the job', async () => {
    mocks.enqueueMergeUnifyJob.mockResolvedValue(job({ status: 'queued', draft_body: null }));
    const { unmount } = render(<Harness />);

    fireEvent.click(screen.getByRole('button', { name: 'Draft with AI' }));
    await screen.findByRole('button', { name: 'Cancel draft' });
    await waitFor(() => expect(mocks.enqueueMergeUnifyJob).toHaveBeenCalled());
    await act(async () => { await Promise.resolve(); });
    unmount();

    expect(mocks.discardMergeUnifyJob).toHaveBeenCalledWith('job-1');
  });

  it('is disabled while the preview is busy or no model can run the draft', async () => {
    mocks.llmRouteStatuses.mockResolvedValue([unifyRoute(false)]);
    render(<Harness />);
    const draftButton = () => screen.getByRole('button', { name: 'Draft with AI' }) as HTMLButtonElement;
    await waitFor(() => expect(draftButton().disabled).toBe(true));
    cleanup();

    mocks.llmRouteStatuses.mockResolvedValue([unifyRoute(true)]);
    render(<Harness busy />);
    expect(draftButton().disabled).toBe(true);
  });
});
