import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { useEffect } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useToastStore } from '../lib/toastStore';
import { passageLocationOf } from '../test/passageLocationFixture';
import type { NoteDto, SearchHit, SearchHitPassage, SearchResults, TextWordingComparison } from '../types';
import { DRAFT_CHANGED_NOTICE } from './applyDraftChange';
import { CompareWithDraftDialog, PASSAGE_CHANGED_NOTICE, PIN_LOCKED_PASSAGE_NOTICE } from './CompareWithDraftDialog';
import type { DraftPassageTarget, DraftSnapshot } from './draftPassageTarget';
import { useQuickLookupLauncher } from './QuickLookupLauncher';

const mocks = vi.hoisted(() => ({
  search: vi.fn<(query: string) => Promise<SearchResults>>(),
  getNote: vi.fn<(id: string) => Promise<NoteDto>>(),
  renderNoteMarkdown: vi.fn(async () => '<p>Checked the mounting angle.</p>'),
  compareTextWording: vi.fn<(own: string, other: string) => Promise<TextWordingComparison>>(),
}));
vi.mock('../lib/api', () => ({ api: mocks }));

const JOURNAL_ID = 'note-journal-04';
const PASSAGE_TEXT = 'Checked the mounting angle at 30 degrees.';
const JOURNAL_BODY = `## Trial 17\n\n${PASSAGE_TEXT}\n\nTail.`;
const DRAFT_TEXT = 'Checked the mounting angle at 35 degrees.';
const VALUE_AT = PASSAGE_TEXT.indexOf('30');

function journalPassage(): SearchHitPassage {
  const { range, fingerprint } = passageLocationOf(JOURNAL_BODY, 'mounting angle at 30');
  return {
    heading: 'Trial 17', heading_slug: 'trial-17', excerpt: '…the mounting angle at 30 degrees.', quote: 'mounting angle at 30',
    match_kind: 'literal', passage_range: range, passage_fingerprint: fingerprint,
  };
}

function journalHit(): SearchHit {
  return {
    note_id: JOURNAL_ID, title: 'Journal', summary: '', snippet: '', first_line: '', categories: [], score: 1, relevance: 0.7,
    ranking_signals: { exact: 1, bm25: 0, vector: 0, total: 1, vector_similarity: 0 },
    object_type: 'note', classification: 'note', updated: '2026-12-01T00:00:00Z', starred: false, body_len: 10,
    status: null, archived: false, marked_for_deletion_at: null, passages: [journalPassage()], source: null,
  } as SearchHit;
}

function journalNote(overrides: Partial<NoteDto> = {}): NoteDto {
  return { id: JOURNAL_ID, title: 'Journal', summary: '', body: JOURNAL_BODY, type: 'note', pin_locked: false, unlocked: false, metadata: {}, ...overrides } as NoteDto;
}

const SELECTION_SNAPSHOT: DraftSnapshot = {
  selectedText: DRAFT_TEXT, sectionText: `Notes\n\n${DRAFT_TEXT}`, spanInSection: { start: 7, end: 7 + DRAFT_TEXT.length }, insertionPoint: 7 + DRAFT_TEXT.length,
};

const differentValue: TextWordingComparison = {
  comparison: {
    relation: 'different_values',
    differences: [{
      own_text: '30', other_text: '35', is_value: true,
      own_range: { byte_start: VALUE_AT, byte_end: VALUE_AT + 2 }, other_range: { byte_start: VALUE_AT, byte_end: VALUE_AT + 2 },
    }],
  },
  compared_first_words_only: null,
};

beforeEach(() => {
  mocks.getNote.mockResolvedValue(journalNote());
  mocks.compareTextWording.mockResolvedValue(differentValue);
  mocks.search.mockResolvedValue({ hits: [journalHit()], facets: [] } as unknown as SearchResults);
  useToastStore.setState({ queuedToasts: [] });
});
afterEach(() => { cleanup(); vi.clearAllMocks(); });

describe('the Compare with draft dialog', () => {
  function renderDialog(snapshot = SELECTION_SNAPSHOT, onApply = vi.fn()) {
    render(<CompareWithDraftDialog hit={journalHit()} passage={journalPassage()} snapshot={snapshot} onApply={onApply} onClose={vi.fn()} />);
    return onApply;
  }

  it('shows the whole passage line beside the draft and marks the differing words on both sides', async () => {
    renderDialog();
    const found = await screen.findByRole('region', { name: 'Found passage' });
    expect(found.textContent).toContain(PASSAGE_TEXT);
    expect(within(found).getByText('30').tagName).toBe('MARK');
    expect(within(screen.getByRole('region', { name: 'Your draft' })).getByText('35').tagName).toBe('MARK');
    expect(screen.getByText(/Different values/)).toBeTruthy();
    expect(mocks.compareTextWording).toHaveBeenCalledWith(PASSAGE_TEXT, DRAFT_TEXT);
    expect(screen.queryByText(PASSAGE_CHANGED_NOTICE)).toBeNull();
  });

  it('says the passage changed since the search, and shows the found words, when its range no longer fits', async () => {
    mocks.getNote.mockResolvedValue(journalNote({ body: `# Added later\n\n${JOURNAL_BODY}` }));
    renderDialog();
    expect(await screen.findByText(PASSAGE_CHANGED_NOTICE)).toBeTruthy();
    expect(screen.getByRole('region', { name: 'Found passage' }).querySelector('pre')?.textContent).toBe('mounting angle at 30');
    // Only the found words are known, so they may be inserted (said again in the preview) but
    // never put in place of the writer's text.
    expect((screen.getByRole('button', { name: 'Replace selection with passage…' }) as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: 'Insert passage at cursor…' }));
    expect(within(screen.getByRole('region', { name: 'Your draft after the change' })).getByText(PASSAGE_CHANGED_NOTICE)).toBeTruthy();
  });

  it('says when only the first words could be compared', async () => {
    mocks.compareTextWording.mockResolvedValue({ ...differentValue, compared_first_words_only: 600 });
    renderDialog();
    expect(await screen.findByText(/only the first 600 words were compared/)).toBeTruthy();
  });

  it('shows nothing of a PIN-locked passage and offers no change', async () => {
    mocks.getNote.mockResolvedValue(journalNote({ pin_locked: true, body: '' }));
    renderDialog();
    expect(await screen.findByText(PIN_LOCKED_PASSAGE_NOTICE)).toBeTruthy();
    expect(mocks.compareTextWording).not.toHaveBeenCalled();
    expect((screen.getByRole('button', { name: 'Insert passage at cursor…' }) as HTMLButtonElement).disabled).toBe(true);
  });

  it('previews a replace with the removed and added text, then hands that change over', async () => {
    const onApply = renderDialog();
    await screen.findByRole('region', { name: 'Found passage' });
    fireEvent.click(screen.getByRole('button', { name: 'Replace selection with passage…' }));
    const preview = screen.getByRole('region', { name: 'Your draft after the change' });
    expect(preview.querySelector('del')?.textContent).toBe(DRAFT_TEXT);
    expect(preview.querySelector('ins')?.textContent).toBe(PASSAGE_TEXT);
    expect(preview.textContent).toContain('Notes');
    fireEvent.click(screen.getByRole('button', { name: 'Replace' }));
    expect(onApply).toHaveBeenCalledWith({ kind: 'replace', markdown: PASSAGE_TEXT });
  });

  it('inserts the passage with a link back to its section, and offers no replace without a selection', async () => {
    const onApply = renderDialog({ selectedText: '', sectionText: 'Notes', spanInSection: null, insertionPoint: 5 });
    await screen.findByRole('region', { name: 'Found passage' });
    expect(screen.queryByRole('button', { name: 'Replace selection with passage…' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Insert passage at cursor…' }));
    fireEvent.click(screen.getByRole('button', { name: 'Insert' }));
    expect(onApply).toHaveBeenCalledWith({
      kind: 'insert', markdown: `${PASSAGE_TEXT}\n\nFrom [Journal › Trial 17](syllepsis://note/${JOURNAL_ID}#trial-17)`,
    });
  });
});

describe('Compare with draft from the lookup while writing', () => {
  const launcherHandle = { open: (_target: DraftPassageTarget | null) => {} };
  function Harness() {
    const { openQuickLookup, quickLookupElement } = useQuickLookupLauncher('note-draft-01');
    useEffect(() => { launcherHandle.open = (draftTarget) => openQuickLookup(null, draftTarget); }, [openQuickLookup]);
    return quickLookupElement;
  }

  function fakeDraftTarget(applies = true) {
    const undo = vi.fn(() => true);
    const outcome = () => (applies ? { applied: true as const, undo } : { applied: false as const });
    return {
      target: { snapshot: SELECTION_SNAPSHOT, insertMarkdown: vi.fn(outcome), replaceSelection: vi.fn(outcome) },
      undo,
    };
  }

  async function openOnPassage(draftTarget: DraftPassageTarget | null) {
    render(<Harness />);
    act(() => launcherHandle.open(draftTarget));
    const input = screen.getByRole('combobox', { name: 'Find a note' });
    fireEvent.change(input, { target: { value: 'mounting angle' } });
    await screen.findByRole('option', { name: /Trial 17/ });
    fireEvent.keyDown(input, { key: 'ArrowDown' });
    return input;
  }

  async function replaceFromTheList() {
    fireEvent.click(screen.getByRole('button', { name: 'Compare with draft…' }));
    await screen.findByRole('region', { name: 'Found passage' });
    fireEvent.click(screen.getByRole('button', { name: 'Replace selection with passage…' }));
    fireEvent.click(screen.getByRole('button', { name: 'Replace' }));
  }

  it('is not offered when the draft cannot be rewritten', async () => {
    await openOnPassage(null);
    expect(screen.queryByRole('button', { name: 'Compare with draft…' })).toBeNull();
  });

  it('replaces the selection in one change, and the toast Undo takes it back', async () => {
    const { target, undo } = fakeDraftTarget();
    await openOnPassage(target);
    await replaceFromTheList();
    await waitFor(() => expect(target.replaceSelection).toHaveBeenCalledWith(PASSAGE_TEXT));
    expect(screen.queryByRole('dialog')).toBeNull();
    const toast = useToastStore.getState().queuedToasts[0];
    expect(toast?.message).toBe('Selection replaced with the passage.');
    toast?.action?.onAction();
    expect(undo).toHaveBeenCalledTimes(1);
  });

  it('refuses, and says so, when the selection changed while comparing', async () => {
    const { target } = fakeDraftTarget(false);
    await openOnPassage(target);
    await replaceFromTheList();
    await waitFor(() => expect(useToastStore.getState().queuedToasts[0]?.message).toBe(DRAFT_CHANGED_NOTICE));
  });

  it('the peek offers it for an unlocked passage note, and not for a PIN-locked one', async () => {
    const input = await openOnPassage(fakeDraftTarget().target);
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(await screen.findByRole('button', { name: 'Compare with draft…' })).toBeTruthy();
    cleanup();

    mocks.getNote.mockResolvedValue(journalNote({ pin_locked: true, body: '' }));
    const lockedInput = await openOnPassage(fakeDraftTarget().target);
    fireEvent.keyDown(lockedInput, { key: 'Enter' });
    await screen.findByText(/PIN-locked/);
    expect(screen.queryByRole('button', { name: 'Compare with draft…' })).toBeNull();
  });
});
