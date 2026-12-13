import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useStore } from '../../lib/store';
import { useToastStore } from '../../lib/toastStore';
import {
  COMMENTARY_EMPTY_TITLE, CommentaryEmptyState, FACT_CHECK_BLOCKED_BY_UNSAVED_TEXT_MESSAGE, FACT_CHECK_QUEUED_MESSAGE,
} from './CommentaryEmptyState';

const mocks = vi.hoisted(() => ({
  enqueueLlmJob: vi.fn(async () => ({ job_id: 'job-1' })),
}));

vi.mock('../../lib/api', () => ({ api: { enqueueLlmJob: mocks.enqueueLlmJob } }));

const toastMessages = () => useToastStore.getState().queuedToasts.map((toast) => toast.message);

describe('CommentaryEmptyState', () => {
  beforeEach(() => {
    mocks.enqueueLlmJob.mockClear();
    useToastStore.getState().dismissAllToasts();
  });
  afterEach(cleanup);

  it('saves the editor text, then queues a fact-check on this note straight away', async () => {
    const order: string[] = [];
    const saveEditorTextFirst = vi.fn(async () => { order.push('save'); return true; });
    mocks.enqueueLlmJob.mockImplementationOnce(async () => { order.push('enqueue'); return { job_id: 'job-1' }; });
    const signalBefore = useStore.getState().llmJobSubmittedSignal;
    render(<CommentaryEmptyState noteId="note-1" saveEditorTextFirst={saveEditorTextFirst} />);

    fireEvent.click(screen.getByRole('button', { name: 'Run fact-check' }));

    await waitFor(() => expect(toastMessages()).toContain(FACT_CHECK_QUEUED_MESSAGE));
    expect(order).toEqual(['save', 'enqueue']);
    expect(mocks.enqueueLlmJob).toHaveBeenCalledWith({ target_note_id: 'note-1', task: 'fact_check' });
    expect(useStore.getState().llmJobSubmittedSignal).toBe(signalBefore + 1);
  });

  it('queues nothing when the unsaved text could not be saved', async () => {
    render(<CommentaryEmptyState noteId="note-1" saveEditorTextFirst={async () => false} />);
    fireEvent.click(screen.getByRole('button', { name: 'Run fact-check' }));
    await waitFor(() => expect(toastMessages()).toContain(FACT_CHECK_BLOCKED_BY_UNSAVED_TEXT_MESSAGE));
    expect(mocks.enqueueLlmJob).not.toHaveBeenCalled();
  });

  it('reports a failed enqueue', async () => {
    mocks.enqueueLlmJob.mockRejectedValueOnce('no fact-check route configured');
    render(<CommentaryEmptyState noteId="note-1" saveEditorTextFirst={async () => true} />);
    fireEvent.click(screen.getByRole('button', { name: 'Run fact-check' }));
    await waitFor(() => expect(toastMessages()).toContain('Could not queue the fact-check: no fact-check route configured'));
  });

  it('is disabled, with the reason, where AI tools cannot run', () => {
    render(<CommentaryEmptyState noteId="note-1" saveEditorTextFirst={async () => true} factCheckDisabledReason="Unlock first" />);
    const button = screen.getByRole('button', { name: 'Run fact-check' }) as HTMLButtonElement;
    expect(button.disabled).toBe(true);
    expect(button.title).toBe('Unlock first');
  });

  it('uses the shared empty-state pattern: a title, a description and one action', () => {
    const { container } = render(<CommentaryEmptyState noteId="note-1" saveEditorTextFirst={async () => true} />);
    const emptyState = container.querySelector('.empty-state.commentary-empty');
    expect(emptyState?.querySelector('.empty-state__title')?.textContent).toBe(COMMENTARY_EMPTY_TITLE);
    expect(emptyState?.querySelector('.empty-state__description')).toBeTruthy();
    expect(emptyState?.querySelectorAll('button')).toHaveLength(1);
  });
});
