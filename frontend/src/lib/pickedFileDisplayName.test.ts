import { describe, expect, it } from 'vitest';
import { pickedFileDisplayName } from './pickedFileDisplayName';

describe('pickedFileDisplayName', () => {
  it('takes the file name from desktop paths', () => {
    expect(pickedFileDisplayName('/Users/a/notes.txt')).toBe('notes.txt');
    expect(pickedFileDisplayName('C:\\Users\\a\\notes.txt')).toBe('notes.txt');
  });

  it('decodes an Android document id to its file name', () => {
    expect(pickedFileDisplayName(
      'content://com.android.providers.downloads.documents/document/raw%3A%2Fstorage%2Femulated%2F0%2FDownload%2Fnotes.txt',
    )).toBe('notes.txt');
  });

  it('keeps an opaque id that is not valid percent-encoding', () => {
    expect(pickedFileDisplayName('content://media/picker/0/1000012%')).toBe('1000012%');
  });
});
