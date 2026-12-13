import { describe, expect, it } from 'vitest';
import {
  EMPTY_IMPORT_SOURCE_CHOICE, importOriginRequestFor, MISSING_SOURCE_TITLE_REASON, sourceChoiceAfterCommit,
  sourceChoiceCommitBlockReason, sourceChoiceForNewPreview, sourceChoiceForPickedFile,
} from './importSourceChoice';

const MINTED_SOURCE_ID = '01jf3k6w0000000000000000cd';
const MINTED_BATCH_ID = '01jf3k6w0000000000000000ab';
const COMMITTED_IDS = { importBatchId: MINTED_BATCH_ID, sourceId: MINTED_SOURCE_ID };
const REMAINDER_WAITS = true;

describe('Import as source choice', () => {
  it('prefills title, kind and file name from a picked PDF', () => {
    const choice = sourceChoiceForPickedFile(EMPTY_IMPORT_SOURCE_CHOICE, '/papers/Chen 2024.pdf');
    expect(choice).toMatchObject({ title: 'Chen 2024', kind: 'pdf', originalFilename: 'Chen 2024.pdf' });
  });

  it('never overwrites a title the writer typed, but follows a new file while still prefilled', () => {
    const prefilled = sourceChoiceForPickedFile(EMPTY_IMPORT_SOURCE_CHOICE, '/papers/chen.pdf');
    expect(sourceChoiceForPickedFile(prefilled, '/notes/talk.md')).toMatchObject({ title: 'talk', kind: 'text' });
    const typed = { ...prefilled, title: 'Chen et al.' };
    expect(sourceChoiceForPickedFile(typed, '/papers/other.pdf').title).toBe('Chen et al.');
  });

  it('sends nothing for own notes, and the source with its minted ids on a retry', () => {
    expect(importOriginRequestFor(EMPTY_IMPORT_SOURCE_CHOICE)).toBeUndefined();
    const choice = { ...sourceChoiceForPickedFile(EMPTY_IMPORT_SOURCE_CHOICE, '/p/chen.pdf'), importAsSource: true };
    expect(importOriginRequestFor(choice)).toEqual({
      import_as_source: true,
      source: { title: 'chen', kind: 'pdf', original_filename: 'chen.pdf' },
    });
    const afterCommit = sourceChoiceAfterCommit(choice, COMMITTED_IDS, REMAINDER_WAITS);
    expect(importOriginRequestFor(afterCommit)).toMatchObject({
      import_batch_id: MINTED_BATCH_ID,
      source: { source_id: MINTED_SOURCE_ID },
    });
    expect(sourceChoiceForNewPreview(afterCommit).pendingRetry).toBeNull();
  });

  it('retries own notes in the same batch, with no source', () => {
    const afterCommit = sourceChoiceAfterCommit(EMPTY_IMPORT_SOURCE_CHOICE, COMMITTED_IDS, REMAINDER_WAITS);
    expect(afterCommit.pendingRetry).toEqual({ importBatchId: MINTED_BATCH_ID, sourceId: null });
    expect(importOriginRequestFor(afterCommit)).toEqual({ import_batch_id: MINTED_BATCH_ID });
  });

  it('ends the continuation once nothing is left, and keeps it when a retry wrote nothing', () => {
    const choice = { ...EMPTY_IMPORT_SOURCE_CHOICE, importAsSource: true, title: 'Chen' };
    const waiting = sourceChoiceAfterCommit(choice, COMMITTED_IDS, REMAINDER_WAITS);
    expect(sourceChoiceAfterCommit(waiting, null, REMAINDER_WAITS)).toBe(waiting);
    expect(sourceChoiceAfterCommit(waiting, COMMITTED_IDS, !REMAINDER_WAITS).pendingRetry).toBeNull();
  });

  it('keeps the source when the same file is picked again while a remainder waits', () => {
    const picked = { ...sourceChoiceForPickedFile(EMPTY_IMPORT_SOURCE_CHOICE, '/p/chen.pdf'), importAsSource: true };
    const waiting = sourceChoiceAfterCommit(picked, COMMITTED_IDS, REMAINDER_WAITS);
    expect(sourceChoiceForPickedFile(waiting, '/p/chen.pdf')).toBe(waiting);
    expect(sourceChoiceForPickedFile(waiting, '/p/other.pdf').pendingRetry).toBeNull();
  });

  it('blocks Import while a source has no title', () => {
    expect(sourceChoiceCommitBlockReason({ ...EMPTY_IMPORT_SOURCE_CHOICE, importAsSource: true })).toBe(MISSING_SOURCE_TITLE_REASON);
    expect(sourceChoiceCommitBlockReason({ ...EMPTY_IMPORT_SOURCE_CHOICE, importAsSource: true, title: 'Chen' })).toBeNull();
    expect(sourceChoiceCommitBlockReason(EMPTY_IMPORT_SOURCE_CHOICE)).toBeNull();
  });
});
