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
