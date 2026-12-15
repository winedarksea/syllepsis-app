import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { CommentaryPanel } from './CommentaryPanel';
import type { CommentarySummary, NoteDto } from '../types';

const summaryCommentary: CommentarySummary = {
  id: 'commentary-1',
  title: 'summarize proposal for Parent',
  body: 'A concise generated summary.',
  metadata: {
    parent_note_id: 'note-1',
    kind: 'proposal',
    status: 'open',
    source: 'ai',
    target_field: 'summary',
    task: 'summarize',
  },
  created: '2026-06-26T00:00:00Z',
  updated: '2026-06-26T00:00:00Z',
  sealed: false,
};

const mocks = vi.hoisted(() => ({
  listCommentary: vi.fn(async () => [summaryCommentary]),
  pinCommentary: vi.fn(async () => ({ id: 'commentary-1' })),
  dismissCommentary: vi.fn(async () => ({ id: 'commentary-1' })),
  applyCommentary: vi.fn(async () => ({ id: 'note-1' })),
}));

vi.mock('../lib/api', () => ({
  api: {
    listCommentary: mocks.listCommentary,
    pinCommentary: mocks.pinCommentary,
    dismissCommentary: mocks.dismissCommentary,
    applyCommentary: mocks.applyCommentary,
    renderNoteMarkdown: vi.fn(async ({ markdown }: { markdown: string }) => `<p>${markdown}</p>`),
  },
}));

vi.mock('../components/Icon', () => ({
  Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span>,
}));

/** The fact-check button saves the editor first; these tests never press it. */
const saveEditorTextFirst = async () => true;

function note(): NoteDto {
  return {
    id: 'note-1',
    type: 'note',
    title: 'Parent',
    summary: '',
    body: 'Parent body',
    categories: [],
    sorted: false,
    metadata: {
      classification: {
        kind: 'note',
        basis: 'none',
        checkability: 'none',
        stability: 'settled',
        priority: 'standard',
        starred: false,
        stylistic_elements: [],
      },
      dates: {
        created: '2026-06-26T00:00:00Z',
        updated: '2026-06-26T00:00:00Z',
      },
      authorship: {},
      packs: {},
      kanban: {},
    },
  } as NoteDto;
}

describe('CommentaryPanel', () => {
  beforeEach(() => {
    cleanup();
    vi.clearAllMocks();
    mocks.listCommentary.mockResolvedValue([summaryCommentary]);
  });

  it('opens focused summary proposal commentary when note lifecycle is omitted', async () => {
    render(
      <CommentaryPanel
        saveEditorTextFirst={saveEditorTextFirst}
        note={note()}
        currentBody="Parent body" textForFactCheck="Parent body"
        focusId="commentary-1"
        onClose={() => {}}
        onApplied={() => {}}
      />,
    );

    await waitFor(() => {
      expect(screen.getByRole('dialog')).not.toBeNull();
    });
    expect(screen.getAllByText('A concise generated summary.').length).toBeGreaterThan(0);
    expect(screen.getByRole('button', { name: 'Apply' })).not.toBeNull();
    expect(screen.getByRole('button', { name: 'Back' })).not.toBeNull();
    expect(screen.getByRole('button', { name: 'Pin' })).not.toBeNull();
    expect(screen.getByRole('button', { name: 'Delete' })).not.toBeNull();
  });

  it('does not reopen focused commentary after pinning it', async () => {
    const pinnedCommentary = {
      ...summaryCommentary,
      metadata: {
        ...summaryCommentary.metadata,
        status: 'pinned' as const,
      },
    };
    mocks.listCommentary
      .mockResolvedValueOnce([summaryCommentary])
      .mockResolvedValueOnce([pinnedCommentary]);

    render(
      <CommentaryPanel
        saveEditorTextFirst={saveEditorTextFirst}
        note={note()}
        currentBody="Parent body" textForFactCheck="Parent body"
        focusId="commentary-1"
        onClose={() => {}}
        onApplied={() => {}}
      />,
    );

    await waitFor(() => expect(screen.getByRole('dialog')).not.toBeNull());
    fireEvent.click(screen.getByRole('button', { name: 'Pin' }));

    await waitFor(() => {
      expect(mocks.pinCommentary).toHaveBeenCalledWith('commentary-1');
      expect(screen.queryByRole('dialog')).toBeNull();
    });
  });

  it('labels destructive pinned commentary action as delete and offers back', async () => {
    mocks.listCommentary.mockResolvedValue([
      {
        ...summaryCommentary,
        metadata: {
          ...summaryCommentary.metadata,
          kind: 'footnote',
          status: 'pinned',
        },
      },
    ]);

    render(
      <CommentaryPanel
        saveEditorTextFirst={saveEditorTextFirst}
        note={note()}
        currentBody="Parent body" textForFactCheck="Parent body"
        focusId="commentary-1"
        onClose={() => {}}
        onApplied={() => {}}
      />,
    );

    await waitFor(() => expect(screen.getByRole('dialog')).not.toBeNull());
    expect(screen.getByRole('button', { name: 'Back' })).not.toBeNull();
    expect(screen.getByRole('button', { name: 'Delete' })).not.toBeNull();
    expect(screen.queryByRole('button', { name: 'Pin' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Dismiss' })).toBeNull();
  });

  it('saves the editor before Apply and does not apply when that fails', async () => {
    const onApplied = vi.fn();
    const prepareForApply = vi.fn(async () => 'Your unsaved changes could not be saved, so nothing was changed.');
    render(
      <CommentaryPanel
        saveEditorTextFirst={saveEditorTextFirst}
        note={note()}
        currentBody="Parent body" textForFactCheck="Parent body"
        focusId="commentary-1"
        onClose={() => {}}
        onApplied={onApplied}
        prepareForApply={prepareForApply}
      />,
    );

    await waitFor(() => expect(screen.getByRole('dialog')).not.toBeNull());
    fireEvent.click(screen.getByRole('button', { name: 'Apply' }));

    expect((await screen.findByRole('alert')).textContent).toMatch(/could not be saved/);
    expect(prepareForApply).toHaveBeenCalledTimes(1);
    expect(mocks.applyCommentary).not.toHaveBeenCalled();
    expect(onApplied).not.toHaveBeenCalled();
  });

  it('applies once the editor has saved', async () => {
    const order: string[] = [];
    mocks.applyCommentary.mockImplementationOnce(async () => { order.push('apply'); return { id: 'note-1' }; });
    render(
      <CommentaryPanel
        saveEditorTextFirst={saveEditorTextFirst}
        note={note()}
        currentBody="Parent body" textForFactCheck="Parent body"
        focusId="commentary-1"
        onClose={() => {}}
        onApplied={() => {}}
        prepareForApply={async () => { order.push('save'); return null; }}
      />,
    );

    await waitFor(() => expect(screen.getByRole('dialog')).not.toBeNull());
    fireEvent.click(screen.getByRole('button', { name: 'Apply' }));
    await waitFor(() => expect(order).toEqual(['save', 'apply']));
  });

  it('shows sealed commentary of a PIN-locked note as sealed and re-lists once the note is unlocked', async () => {
    const sealedCommentary: CommentarySummary = {
      ...summaryCommentary,
      body: '',
      sealed: true,
      metadata: { ...summaryCommentary.metadata, target_field: 'body', task: 'rewrite' },
    };
    const openedCommentary: CommentarySummary = {
      ...sealedCommentary,
      body: 'The unsealed rewrite.',
      sealed: false,
    };
    mocks.listCommentary
      .mockResolvedValueOnce([sealedCommentary])
      .mockResolvedValueOnce([openedCommentary]);
    const lockedNote = { ...note(), pin_locked: true, unlocked: false, body: '' } as NoteDto;

    const { rerender } = render(
      <CommentaryPanel
        saveEditorTextFirst={saveEditorTextFirst}
        note={lockedNote}
        currentBody="" textForFactCheck=""
        focusId="commentary-1"
        onClose={() => {}}
        onApplied={() => {}}
      />,
    );

    await waitFor(() => expect(screen.getByRole('dialog')).not.toBeNull());
    expect(screen.getAllByText(/Sealed with this PIN-locked note/).length).toBeGreaterThan(0);
    expect((screen.getByRole('button', { name: 'Apply' }) as HTMLButtonElement).disabled).toBe(true);

    rerender(
      <CommentaryPanel
        saveEditorTextFirst={saveEditorTextFirst}
        note={{ ...lockedNote, unlocked: true, body: 'Parent body' }}
        currentBody="Parent body" textForFactCheck="Parent body"
        focusId="commentary-1"
        onClose={() => {}}
        onApplied={() => {}}
      />,
    );

    await waitFor(() => expect(mocks.listCommentary).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(screen.queryAllByText(/Sealed with this PIN-locked note/)).toHaveLength(0));
    expect((screen.getByRole('button', { name: 'Apply' }) as HTMLButtonElement).disabled).toBe(false);
  });

  it('treats a passing gate verdict that does not record the checked text as needing a new check', async () => {
    const bodyProposal: CommentarySummary = {
      ...summaryCommentary,
      metadata: { ...summaryCommentary.metadata, target_field: 'body', task: 'rewrite' },
    };
    const factCheck = (checkedTextSha256: string | null): CommentarySummary => ({
      ...summaryCommentary,
      id: 'fact-check-1',
      title: 'fact_check proposal for Parent',
      body: 'Fine.',
      metadata: {
        ...summaryCommentary.metadata,
        kind: 'fact_check',
        target_field: null,
        task: 'fact_check',
        fact_check_passed: true,
        fact_checked_text_sha256: checkedTextSha256,
        approves_commentary_id: 'commentary-1',
      },
    });
    const gated = note();
    gated.metadata.lifecycle = { ...(gated.metadata.lifecycle ?? {}), lock: 'fact_check_gate' } as typeof gated.metadata.lifecycle;

    for (const [checkedTextSha256, badge, applyEnabled] of [
      [null, 'Fact-check: Run again', false],
      ['abc123', 'Fact-check: Passed', true],
    ] as const) {
      cleanup();
      mocks.listCommentary.mockResolvedValue([bodyProposal, factCheck(checkedTextSha256)]);
      render(
        <CommentaryPanel saveEditorTextFirst={saveEditorTextFirst} note={gated} currentBody="Parent body" textForFactCheck="Parent body" focusId="commentary-1" onClose={() => {}} onApplied={() => {}} />,
      );
      await waitFor(() => expect(screen.getAllByText(badge).length).toBeGreaterThan(0));
      expect((screen.getByRole('button', { name: 'Apply' }) as HTMLButtonElement).disabled).toBe(!applyEnabled);
    }
  });

  it('dates a fact-check and asks for a new one once the text it read has changed', async () => {
    const parentBodySha256 = 'f776aa8a5c52d592430b3d43de7810eac11e5de6dd7f9857e4d65bb4bc6a7692';
    const checkOfNote: CommentarySummary = {
      ...summaryCommentary,
      id: 'fact-check-1',
      body: 'Looks sound.',
      metadata: {
        ...summaryCommentary.metadata,
        kind: 'fact_check',
        target_field: null,
        task: 'fact_check',
        fact_check_passed: true,
        fact_checked_text_sha256: parentBodySha256,
      },
    };
    mocks.listCommentary.mockResolvedValue([checkOfNote]);
    const panel = (currentBody: string) => (
      <CommentaryPanel saveEditorTextFirst={saveEditorTextFirst} note={note()} currentBody={currentBody} textForFactCheck={currentBody} focusId="fact-check-1" onClose={() => {}} onApplied={() => {}} />
    );
    const { rerender } = render(panel('Parent body'));
    expect(await screen.findByText(/has not changed since/)).toBeTruthy();
    expect(screen.getAllByText(/Checked .*2026/).length).toBeGreaterThan(0);
    expect(screen.queryByText('Text changed: check again')).toBeNull();

    rerender(panel('Parent body, edited'));
    expect(await screen.findByText('Text changed: check again')).toBeTruthy();
    expect(screen.getByText(/run Fact-check again/)).toBeTruthy();
  });
});
