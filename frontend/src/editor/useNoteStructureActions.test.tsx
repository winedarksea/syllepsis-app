// Split sends the previewed text around the split point, and after core refuses (the note changed
// on disk since the dialog opened) the editor reloads and the dialog moves to the reloaded text.
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { createRef, useRef } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { useNoteStructureActions } from './useNoteStructureActions';
import { unlockedNote } from './editorTestFixtures';

const mocks = vi.hoisted(() => ({
  splitNote: vi.fn(),
}));

vi.mock('../lib/api', () => ({
  api: {
    splitNote: mocks.splitNote,
    noteHeadingSplitPoints: vi.fn(async () => []),
    extractNoteRange: vi.fn(),
  },
}));

afterEach(cleanup);

const PREVIEWED_BODY = 'alpha beta';
const CHANGED_ON_DISK_BODY = 'alpha gamma delta';
const NOTE_CHANGED_REFUSAL = 'the note changed since the split point was chosen, so nothing was split; choose where to split again';

function StructureActionsHost({ reloadFromDisk }: { reloadFromDisk: (currentBodyRef: { current: string }) => Promise<void> }) {
  const currentBodyRef = useRef(PREVIEWED_BODY);
  const rawTextareaRef = createRef<HTMLTextAreaElement>();
  const textarea = document.createElement('textarea');
  textarea.value = PREVIEWED_BODY;
  textarea.setSelectionRange('alpha '.length, 'alpha '.length);
  (rawTextareaRef as { current: HTMLTextAreaElement | null }).current = textarea;
  const { structureMenuItems, structureDialogs } = useNoteStructureActions({
    note: unlockedNote({ body: PREVIEWED_BODY }),
    mode: 'source',
    currentBodyRef,
    rawTextareaRef,
    flushPendingBody: () => {},
    persistBeforeLeaving: async () => true,
    reloadFromDisk: () => reloadFromDisk(currentBodyRef),
    unsavedTextBlockedMessage: 'unsaved',
    onNoteRestructured: () => {},
    openNote: () => {},
  });
  const split = structureMenuItems.find((item) => 'key' in item && item.key === 'split') as { onSelect: () => void };
  return (
    <>
      <button type="button" onClick={split.onSelect}>Open split</button>
      {structureDialogs}
    </>
  );
}

describe('useNoteStructureActions split', () => {
  it('sends the previewed text around the split point, and after a refusal previews the reloaded text', async () => {
    mocks.splitNote.mockRejectedValueOnce(NOTE_CHANGED_REFUSAL);
    const reloadFromDisk = vi.fn(async (currentBodyRef: { current: string }) => {
      currentBodyRef.current = CHANGED_ON_DISK_BODY;
    });
    render(<StructureActionsHost reloadFromDisk={reloadFromDisk} />);

    fireEvent.click(screen.getByRole('button', { name: 'Open split' }));
    expect((screen.getByRole('radio', { name: 'Split at cursor' }) as HTMLInputElement).checked).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: 'Split note' }));

    await waitFor(() => expect(mocks.splitNote).toHaveBeenCalledWith({
      note_id: unlockedNote().id,
      split_at: 'alpha '.length,
      expected_text_before_split: 'alpha ',
      expected_text_after_split: 'beta',
      second_title: null,
    }));
    expect((await screen.findByRole('alert')).textContent).toContain('the note changed since the split point was chosen');
    expect(reloadFromDisk).toHaveBeenCalled();
    // The preview now shows the text on disk, so choosing again cuts what is stored.
    expect(await screen.findByText('gamma delta')).toBeTruthy();
  });
});
