// Duplicate Review ▸ Questions: resume, edit, resolve, reopen and delete a saved question.

import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useConfirmDialogStore } from '../../lib/confirmDialogStore';
import { useNoteHeadingJumpStore } from '../../lib/noteHeadingJump';
import { useStore } from '../../lib/store';
import type { OpenQuestion } from '../../types';
import { noteboxNoteFixture } from '../noteboxTestFixtures';
import { OpenQuestionsPanel } from './OpenQuestionsPanel';
import { dropQuestionDraftsAboutNote } from './questionDrafts';
import { unresolvedQuestionCountForImport, useOpenQuestions } from './useOpenQuestions';

const mocks = vi.hoisted(() => ({
  listOpenQuestions: vi.fn<() => Promise<OpenQuestion[]>>(),
  updateOpenQuestionText: vi.fn<(id: string, text: string) => Promise<void>>(),
  resolveOpenQuestion: vi.fn<(id: string) => Promise<void>>(),
  reopenOpenQuestion: vi.fn<(id: string) => Promise<void>>(),
  deleteOpenQuestion: vi.fn<(id: string) => Promise<void>>(),
}));
vi.mock('../../lib/api', () => ({ api: mocks }));
vi.mock('../duplicates/CompareNotesDialog', () => ({ CompareNotesDialog: () => <div role="dialog" aria-label="Compare stub" /> }));

const QUESTION_TEXT = 'Once, or before every session?';
let stored: OpenQuestion[];

function openQuestion(overrides: Partial<OpenQuestion> = {}): OpenQuestion {
  return {
    id: 'q1',
    first: { note_id: 'setup', title: 'Setup notes', heading_slug: 'speaker-setup' },
    second: { note_id: 'bench', title: 'Bench log' },
    text: QUESTION_TEXT, created_at: '2026-12-14T09:00:00Z', updated_at: '2026-12-14T09:00:00Z', resolved_at: null,
    ...overrides,
  };
}
function changeStored(id: string, change: Partial<OpenQuestion>) {
  stored = stored.map((question) => (question.id === id ? { ...question, ...change } : question));
}

beforeEach(() => {
  stored = [openQuestion()];
  mocks.listOpenQuestions.mockImplementation(async () => stored);
  mocks.updateOpenQuestionText.mockImplementation(async (id, text) => changeStored(id, { text }));
  mocks.resolveOpenQuestion.mockImplementation(async (id) => changeStored(id, { resolved_at: '2026-12-15T09:00:00Z' }));
  mocks.reopenOpenQuestion.mockImplementation(async (id) => changeStored(id, { resolved_at: null }));
  mocks.deleteOpenQuestion.mockImplementation(async (id) => { stored = stored.filter((question) => question.id !== id); });
});
afterEach(() => { cleanup(); vi.clearAllMocks(); });

function Panel() {
  const state = useOpenQuestions();
  return <OpenQuestionsPanel state={state} onRetry={state.reload} onMerged={vi.fn()} />;
}

describe('OpenQuestionsPanel', () => {
  it('resolves and reopens a question', async () => {
    render(<Panel />);
    fireEvent.click(await screen.findByRole('button', { name: 'Resolve' }));
    expect(await screen.findByText('Resolved (1)')).toBeTruthy();
    expect(screen.getByText('No unresolved questions')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Reopen', hidden: true }));
    expect(await screen.findByRole('list', { name: 'Unresolved questions' })).toBeTruthy();
  });

  it('opens a note on the section the question names', async () => {
    render(<Panel />);
    fireEvent.click(await screen.findByRole('button', { name: 'Setup notes › speaker setup' }));
    expect(useStore.getState().editingNoteId).toBe('setup');
    expect(useNoteHeadingJumpStore.getState().pendingJump).toMatchObject({ noteId: 'setup', headingSlug: 'speaker-setup' });
  });

  it('brings back a half-typed edit after the view went away, until a note is locked', async () => {
    const { unmount } = render(<Panel />);
    fireEvent.click(await screen.findByRole('button', { name: 'Edit' }));
    fireEvent.change(screen.getByRole('textbox', { name: 'Question text' }), { target: { value: 'Reworded' } });
    unmount();
    const second = render(<Panel />);
    expect((await screen.findByRole('textbox', { name: 'Question text' }) as HTMLTextAreaElement).value).toBe('Reworded');
    second.unmount();
    dropQuestionDraftsAboutNote('bench');
    render(<Panel />);
    fireEvent.click(await screen.findByRole('button', { name: 'Edit' }));
    fireEvent.change(screen.getByRole('textbox', { name: 'Question text' }), { target: { value: 'Final wording' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save question' }));
    expect(await screen.findByText('Final wording')).toBeTruthy();
  });

  it('deletes only after confirming', async () => {
    render(<Panel />);
    fireEvent.click(await screen.findByRole('button', { name: 'Delete' }));
    expect(mocks.deleteOpenQuestion).not.toHaveBeenCalled();
    const { pendingRequests, answerRequest } = useConfirmDialogStore.getState();
    await act(async () => { answerRequest(pendingRequests[0].requestId, true); });
    await waitFor(() => expect(screen.queryByText(QUESTION_TEXT)).toBeNull());
  });

  it('names one note, with no comparison, once the two were merged together', async () => {
    stored = [openQuestion({ second: { note_id: 'setup', title: 'Setup notes', merged_from_note_id: 'bench' } })];
    render(<Panel />);
    const sides = await screen.findByRole('list', { name: 'Notes in question' });
    expect(within(sides).getAllByRole('button')).toHaveLength(1);
    expect(screen.getByText('The two notes were merged into this one.')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Compare' })).toBeNull();
  });
});

it('counts an import\'s unresolved questions once each, leaving out resolved ones and other imports', () => {
  const inBatch = (id: string, batchId: string) => {
    const note = noteboxNoteFixture({ id, title: id });
    return { ...note, metadata: { ...note.metadata, origin: { import_batch: { id: batchId, label: '' } } } };
  };
  const notes = [inBatch('setup', 'batch'), inBatch('bench', 'batch'), inBatch('other', 'older')];
  const questions = [
    openQuestion(),
    openQuestion({ id: 'q2', resolved_at: '2026-12-15T09:00:00Z' }),
    openQuestion({ id: 'q3', first: { note_id: 'other', title: 'Other' }, second: { note_id: 'own', title: 'Own' } }),
  ];
  expect(unresolvedQuestionCountForImport(questions, notes, 'batch')).toBe(1);
  expect(unresolvedQuestionCountForImport(questions, notes, null)).toBe(0);
});
