// The copy-link control beside each passage: it names its target, copies that passage's link, and
// never copies a section link that could open another section.

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { unlockedNote } from '../../editor/editorTestFixtures';
import { useToastStore } from '../../lib/toastStore';
import { searchHit } from '../../test/searchHitFixture';
import type { NoteDto, SearchHitPassage } from '../../types';
import { SearchHitPassages } from './SearchHitPassages';

const mocks = vi.hoisted(() => ({
  getNote: vi.fn<(id: string) => Promise<NoteDto>>(),
  copyTextToClipboard: vi.fn<(text: string) => Promise<boolean>>(async () => true),
}));
vi.mock('../../lib/api', () => ({ api: { getNote: mocks.getNote } }));
vi.mock('../../lib/clipboard', () => ({ copyTextToClipboard: mocks.copyTextToClipboard }));

const NOTE_ID = 'journal-01jf0000';

function passage(heading: string | null, headingSlug: string | null, quote: string): SearchHitPassage {
  return { heading, heading_slug: headingSlug, excerpt: quote, quote, match_kind: 'literal' };
}

function renderPassages(passages: SearchHitPassage[], body: string) {
  mocks.getNote.mockResolvedValue(unlockedNote({ id: NOTE_ID, title: 'Journal', body }));
  const handlers = { onOpenPassage: vi.fn(), onRowKeyDown: vi.fn(), onFocus: vi.fn() };
  render(
    <SearchHitPassages hit={searchHit(NOTE_ID, 'Journal', { passages })} query="mounting" resultIndex={0} tabbable {...handlers} />,
  );
  return handlers;
}

const toastMessages = () => useToastStore.getState().queuedToasts.map((toast) => toast.message);

describe('copy link to a passage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useToastStore.setState({ queuedToasts: [] });
  });
  afterEach(cleanup);

  it('copies the second passage, not the first', async () => {
    const { onOpenPassage } = renderPassages(
      [passage('Trial 14', 'trial-14', 'a mounting'), passage('Trial 17', 'trial-17', 'b mounting')],
      '## Trial 14\n\na mounting\n\n## Trial 17\n\nb mounting',
    );
    expect(screen.getByRole('button', { name: 'Copy link to Trial 14' })).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Copy link to Trial 17' }));
    await waitFor(() => expect(mocks.copyTextToClipboard).toHaveBeenCalledWith(`[Journal › Trial 17](syllepsis://note/${NOTE_ID}#trial-17)`));
    expect(toastMessages()).toEqual(['Copied a link to “Trial 17”.']);
    expect(onOpenPassage).not.toHaveBeenCalled();
  });

  it('offers a labelled note link for a passage with no heading, without reading the note', async () => {
    renderPassages([passage(null, null, 'mounting')], 'mounting');
    fireEvent.click(screen.getByRole('button', { name: 'Copy note link' }));
    await waitFor(() => expect(mocks.copyTextToClipboard).toHaveBeenCalledWith(`[Journal](syllepsis://note/${NOTE_ID})`));
    expect(mocks.getNote).not.toHaveBeenCalled();
  });

  it('relabels itself on hover when the heading repeats in the note', async () => {
    renderPassages([passage('Setup', 'setup', 'mounting')], '## Setup\n\nmounting\n\n## Setup\n\nother');
    fireEvent.pointerEnter(screen.getByRole('button', { name: 'Copy link to Setup' }));
    const noteLinkButton = await screen.findByRole('button', { name: 'Copy note link' });
    expect(noteLinkButton.textContent).toContain('Note');
    expect(noteLinkButton.title).toContain('more than once');
  });

  it('copies nothing when a press finds the heading repeated, and offers the note link instead', async () => {
    renderPassages([passage('Setup', 'setup', 'mounting')], '## Setup\n\nmounting\n\n## Setup\n\nother');
    fireEvent.click(screen.getByRole('button', { name: 'Copy link to Setup' }));
    await waitFor(() => expect(toastMessages()[0]).toContain('“Setup” is a heading more than once'));
    expect(mocks.copyTextToClipboard).not.toHaveBeenCalled();
    const { action } = useToastStore.getState().queuedToasts[0];
    expect(action?.label).toBe('Copy note link');
    action?.onAction();
    await waitFor(() => expect(mocks.copyTextToClipboard).toHaveBeenCalledWith(`[Journal](syllepsis://note/${NOTE_ID})`));
  });

  it.each(['hover', 'press'] as const)('reads the note again on the next %s after a failed read', async (nextAction) => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    renderPassages([passage('Trial 17', 'trial-17', 'mounting')], '## Trial 17\n\nmounting');
    mocks.getNote.mockRejectedValueOnce(new Error('book is busy'));
    fireEvent.pointerEnter(screen.getByRole('button', { name: 'Copy link to Trial 17' }));
    const noteLinkButton = await screen.findByRole('button', { name: 'Copy note link' });
    expect(noteLinkButton.title).toContain('could not be checked');

    if (nextAction === 'hover') fireEvent.pointerEnter(noteLinkButton);
    else fireEvent.click(noteLinkButton);
    expect(await screen.findByRole('button', { name: 'Copy link to Trial 17' })).toBeTruthy();
    expect(mocks.getNote).toHaveBeenCalledTimes(2);
    // A press copies what the button said when it was pressed.
    expect(mocks.copyTextToClipboard.mock.calls).toEqual(
      nextAction === 'press' ? [[`[Journal](syllepsis://note/${NOTE_ID})`]] : [],
    );
  });

  it('passes the arrow keys to the row but keeps Enter for itself', () => {
    const { onRowKeyDown } = renderPassages([passage('Trial 14', 'trial-14', 'mounting')], '## Trial 14\n\nmounting');
    const button = screen.getByRole('button', { name: 'Copy link to Trial 14' });
    fireEvent.keyDown(button, { key: 'Enter' });
    expect(onRowKeyDown).not.toHaveBeenCalled();
    fireEvent.keyDown(button, { key: 'ArrowDown' });
    expect(onRowKeyDown).toHaveBeenCalledTimes(1);
  });
});
