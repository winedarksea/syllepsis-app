import { describe, expect, it } from 'vitest';
import { currentPossibleWriteRevision, recordInvokedCommand } from './ipcWriteRevision';

describe('possible-write revision', () => {
  it('ignores read-only commands and counts every other command, known or not', () => {
    const start = currentPossibleWriteRevision();
    recordInvokedCommand('get_note');
    recordInvokedCommand('list_notes');
    recordInvokedCommand('note_editing_finished');
    expect(currentPossibleWriteRevision()).toBe(start);

    recordInvokedCommand('update_note');
    recordInvokedCommand('a_command_added_later');
    expect(currentPossibleWriteRevision()).toBe(start + 2);
  });
});

describe('placement commands', () => {
  it('counts the dialog previews and target list as read-only, and its commits as writes', () => {
    const start = currentPossibleWriteRevision();
    recordInvokedCommand('preview_note_placement');
    recordInvokedCommand('preview_note_removal');
    recordInvokedCommand('placement_targets');
    recordInvokedCommand('placement_suggestions');
    expect(currentPossibleWriteRevision()).toBe(start);

    recordInvokedCommand('place_note');
    recordInvokedCommand('remove_note_from_book');
    expect(currentPossibleWriteRevision()).toBe(start + 2);
  });
});
