import { describe, expect, it } from 'vitest';
import {
  EMPTY_IMPORT_SOURCE_CHOICE, importSourceOriginFields, MISSING_SOURCE_TITLE_REASON, sourceChoiceAfterCommit,
  sourceChoiceCommitBlockReason, sourceChoiceForNewImport, sourceChoiceForNewPreview, sourceChoiceForPickedFile,
} from './importSourceChoice';

const MINTED_SOURCE_ID = '01jf3k6w0000000000000000cd';
const PART_WAY_COMMIT = { savedAnyNote: true, savedUnderSourceId: MINTED_SOURCE_ID, remainderWaitsForRetry: true };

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

  it('sends no source fields for own notes, and the source with its saved id on a retry', () => {
    expect(importSourceOriginFields(EMPTY_IMPORT_SOURCE_CHOICE)).toEqual({});
    const choice = { ...sourceChoiceForPickedFile(EMPTY_IMPORT_SOURCE_CHOICE, '/p/chen.pdf'), importAsSource: true };
    expect(importSourceOriginFields(choice)).toEqual({
      import_as_source: true,
      source: { title: 'chen', kind: 'pdf', original_filename: 'chen.pdf' },
    });
    const afterCommit = sourceChoiceAfterCommit(choice, PART_WAY_COMMIT);
    expect(importSourceOriginFields(afterCommit)).toMatchObject({ source: { source_id: MINTED_SOURCE_ID } });
    expect(sourceChoiceForNewPreview(afterCommit).pendingRetry).toBeNull();
  });

  it('locks own notes for the retry too, with no source', () => {
    const afterCommit = sourceChoiceAfterCommit(EMPTY_IMPORT_SOURCE_CHOICE, PART_WAY_COMMIT);
    expect(afterCommit.pendingRetry).toEqual({ sourceId: null });
    expect(importSourceOriginFields(afterCommit)).toEqual({});
  });

  it('ends the continuation once nothing is left, and keeps it when a retry saved nothing', () => {
    const choice = { ...EMPTY_IMPORT_SOURCE_CHOICE, importAsSource: true, title: 'Chen' };
    const waiting = sourceChoiceAfterCommit(choice, PART_WAY_COMMIT);
    const savedNothing = { savedAnyNote: false, savedUnderSourceId: null, remainderWaitsForRetry: false };
    expect(sourceChoiceAfterCommit(waiting, savedNothing)).toBe(waiting);
    expect(sourceChoiceAfterCommit(waiting, { ...PART_WAY_COMMIT, remainderWaitsForRetry: false }).pendingRetry).toBeNull();
  });

  it('keeps the source for the remainder whatever file is picked, and prefills on the next preview', () => {
    const picked = { ...sourceChoiceForPickedFile(EMPTY_IMPORT_SOURCE_CHOICE, '/p/chen.pdf'), importAsSource: true };
    const waiting = sourceChoiceAfterCommit(picked, PART_WAY_COMMIT);
    expect(sourceChoiceForPickedFile(waiting, '/p/chen.pdf')).toBe(waiting);
    expect(sourceChoiceForPickedFile(waiting, '/p/other.pdf')).toBe(waiting);
    const nextImport = sourceChoiceForNewImport(waiting, 'other.pdf');
    expect(nextImport).toMatchObject({ pendingRetry: null, title: 'other', originalFilename: 'other.pdf' });
  });

  it('keeps a kind the writer chose when the same file is previewed again', () => {
    const picked = { ...sourceChoiceForPickedFile(EMPTY_IMPORT_SOURCE_CHOICE, '/p/chen.pdf'), kind: 'book' };
    expect(sourceChoiceForNewImport(picked, 'chen.pdf').kind).toBe('book');
  });

  it('blocks Import while a source has no title', () => {
    expect(sourceChoiceCommitBlockReason({ ...EMPTY_IMPORT_SOURCE_CHOICE, importAsSource: true })).toBe(MISSING_SOURCE_TITLE_REASON);
    expect(sourceChoiceCommitBlockReason({ ...EMPTY_IMPORT_SOURCE_CHOICE, importAsSource: true, title: 'Chen' })).toBeNull();
    expect(sourceChoiceCommitBlockReason(EMPTY_IMPORT_SOURCE_CHOICE)).toBeNull();
  });
});
