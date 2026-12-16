import { describe, expect, it } from 'vitest';
import { importBatchOriginFor, PASTED_TEXT_IMPORT_LABEL } from '../text-import/importBatchOrigin';
import { importPreviewSections, NO_SECTION_LABEL } from '../text-import/importSectionIndex';
import type { EditableImportItem } from '../text-import/previewItemKeys';
import { previewItem } from '../text-import/textImportTestFixtures';
import {
  importBatchShown, importBatchToResume, importReviewAttentionParts, importReviewProgressText,
} from './importReviewProgress';
import { importReviewGroupHeadings, orderNotesByImportReviewGroup, withEachRepeatPairOnce } from './noteboxImportGroups';
import { importBatchSummary, importedNote, possibleRepeat } from './importReviewTestFixtures';

const BATCH_ID = '01jf3k6w0000000000000000aa';
const identityLabel = (name: string) => name;

describe('import review progress', () => {
  it('reads "n of m sorted" and names only the parts that need attention', () => {
    const batch = importBatchSummary({
      id: BATCH_ID, total_count: 23, reviewed_count: 8, uncategorized_count: 3, possible_repeats: [possibleRepeat('a')],
    });
    expect(importReviewProgressText(batch)).toBe('8 of 23 sorted');
    expect(importReviewAttentionParts(batch)).toEqual(['3 uncategorized', '1 possible repeat']);
    expect(importReviewAttentionParts(importBatchSummary({ id: BATCH_ID }))).toEqual([]);
  });

  it('resumes the newest unfinished import, and This import keeps a chosen one while it exists', () => {
    const finished = importBatchSummary({ id: 'newest', total_count: 2, reviewed_count: 2 });
    const unfinished = importBatchSummary({ id: 'older', total_count: 2, reviewed_count: 1 });
    expect(importBatchToResume([finished, unfinished])?.id).toBe('older');
    expect(importBatchShown([finished, unfinished], 'newest')?.id).toBe('newest');
    expect(importBatchShown([finished, unfinished], 'purged')?.id).toBe('older');
    expect(importBatchShown([finished], null)?.id).toBe('newest');
    expect(importBatchShown([], null)).toBeNull();
  });
});

describe('This import groups', () => {
  const notes = [
    importedNote(BATCH_ID, { id: 'loose', title: 'Loose' }),
    importedNote(BATCH_ID, { id: 'trial', title: 'Trial', categories: ['trials'] }),
    importedNote(BATCH_ID, { id: 'repeat', title: 'Repeat', categories: ['trials'] }),
    importedNote(BATCH_ID, { id: 'method', title: 'Method', categories: ['method'] }),
  ];
  const repeats = new Map([['repeat', possibleRepeat('repeat')]]);

  it('orders possible repeats, then categories by name, then Uncategorized, keeping the sort within a group', () => {
    const ordered = orderNotesByImportReviewGroup(notes, repeats, identityLabel);
    expect(ordered.map((note) => note.id)).toEqual(['repeat', 'method', 'trial', 'loose']);
  });

  it('lists two notes that repeat each other once, and both when one half is filtered out', () => {
    const pair = new Map([['repeat', possibleRepeat('repeat', { match_note_id: 'trial', match_is_same_pair: true })]]);
    const ids = (listed: typeof notes) => withEachRepeatPairOnce(listed, pair).map((note) => note.id);
    expect(ids(notes)).toEqual(['loose', 'repeat', 'method']);
    expect(ids(notes.filter((note) => note.id !== 'repeat'))).toEqual(['loose', 'trial', 'method']);
  });

  it('heads each group once, over its first note, with the whole group count', () => {
    const ordered = orderNotesByImportReviewGroup([...notes, importedNote(BATCH_ID, { id: 'loose-2', title: 'Loose 2' })], repeats, identityLabel);
    const headings = importReviewGroupHeadings(ordered, repeats, identityLabel);
    expect([...headings.entries()].map(([noteId, heading]) => [noteId, heading.label, heading.noteCount])).toEqual([
      ['repeat', 'Possible repeats', 1],
      ['method', 'method', 1],
      ['trial', 'trials', 1],
      ['loose', 'Uncategorized', 2],
    ]);
  });
});

describe('import preview section index', () => {
  const editable = (index: number, section: string | null): EditableImportItem => ({
    ...previewItem(index, `Item ${index}`), category_context: section, accepted: true, preview_item_key: `1:${index}`,
  });

  it('lists sections in reading order with their note counts and first positions', () => {
    const sections = importPreviewSections([editable(0, null), editable(1, 'trials'), editable(2, 'trials'), editable(3, 'method')]);
    expect(sections).toEqual([
      { label: NO_SECTION_LABEL, firstPosition: 0, noteCount: 1 },
      { label: '#trials', firstPosition: 1, noteCount: 2 },
      { label: '#method', firstPosition: 3, noteCount: 1 },
    ]);
  });

  it('is empty when the split found no headings', () => {
    expect(importPreviewSections([editable(0, null), editable(1, null)])).toEqual([]);
  });
});

describe('import batch origin', () => {
  it('starts a batch labelled by the picked file, and a retry reuses the saved batch', () => {
    expect(importBatchOriginFor({ importBatchId: null, importBatchLabel: 'left from a failed attempt', sourceFileName: 'trials.md' }))
      .toEqual({ import_batch_label: 'trials.md' });
    expect(importBatchOriginFor({ importBatchId: BATCH_ID, importBatchLabel: null, sourceFileName: null }))
      .toEqual({ import_batch_id: BATCH_ID, import_batch_label: PASTED_TEXT_IMPORT_LABEL });
  });
});
