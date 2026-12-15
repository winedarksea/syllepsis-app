import { beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../../lib/api';
import { useStore } from '../../lib/store';
import { useToastStore } from '../../lib/toastStore';
import type { NoteDto } from '../../types';
import { openLinkedTask } from './openLinkedTask';

vi.mock('@tauri-apps/api/app', () => ({ onBackButtonPress: vi.fn() }));
vi.mock('../../lib/api', () => ({ api: { resolveNoteLink: vi.fn(), getNote: vi.fn() } }));

const openNote = vi.fn<(noteId: string) => void>();
const latestToast = () => useToastStore.getState().queuedToasts.at(-1);
const noteWithLifecycle = (lifecycle: object) => ({ id: 'linked', title: 'Secret plan', metadata: { lifecycle } } as unknown as NoteDto);

beforeEach(() => {
  openNote.mockReset();
  useToastStore.getState().dismissAllToasts();
  vi.mocked(api.resolveNoteLink).mockReset().mockResolvedValue('linked');
  vi.mocked(api.getNote).mockReset().mockResolvedValue(noteWithLifecycle({}));
});

describe('openLinkedTask', () => {
  it('opens the note the link leads to, following a merge', async () => {
    vi.mocked(api.resolveNoteLink).mockResolvedValue('merge-target');
    await openLinkedTask('linked', 'follow-up', openNote);
    expect(openNote).toHaveBeenCalledWith('merge-target');
  });

  it('explains a trashed note, without its title, and offers the Trash', async () => {
    vi.mocked(api.getNote).mockResolvedValue(noteWithLifecycle({ marked_for_deletion_at: '2026-07-04T00:00:00Z' }));
    await openLinkedTask('linked', 'follow-up', openNote);
    expect(openNote).not.toHaveBeenCalled();
    expect(latestToast()?.message).toBe('The follow-up is in the Trash.');
    latestToast()?.action?.onAction();
    expect(useStore.getState().view).toBe('trash');
  });

  it('explains a deleted note', async () => {
    vi.mocked(api.resolveNoteLink).mockResolvedValue(null);
    await openLinkedTask('linked', 'original task', openNote);
    expect(openNote).not.toHaveBeenCalled();
    expect(latestToast()?.message).toBe('The original task is no longer in this book.');
  });
});
