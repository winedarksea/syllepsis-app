import { describe, expect, it } from 'vitest';
import {
  EMPTY_IMPORT_SOURCE_CHOICE, importOriginRequestFor, MISSING_SOURCE_TITLE_REASON, sourceChoiceAfterCommit,
  sourceChoiceCommitBlockReason, sourceChoiceForNewPreview, sourceChoiceForPickedFile,
} from './importSourceChoice';

const MINTED_SOURCE_ID = '01jf3k6w0000000000000000cd';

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

  it('sends nothing for own notes, and the source with its minted id on a retry', () => {
    expect(importOriginRequestFor(EMPTY_IMPORT_SOURCE_CHOICE)).toBeUndefined();
    const choice = { ...sourceChoiceForPickedFile(EMPTY_IMPORT_SOURCE_CHOICE, '/p/chen.pdf'), importAsSource: true };
    expect(importOriginRequestFor(choice)).toEqual({
      import_as_source: true,
      source: { title: 'chen', kind: 'pdf', original_filename: 'chen.pdf' },
    });
    const afterCommit = sourceChoiceAfterCommit(choice, MINTED_SOURCE_ID);
    expect(importOriginRequestFor(afterCommit)?.source?.source_id).toBe(MINTED_SOURCE_ID);
    expect(sourceChoiceForNewPreview(afterCommit).sourceId).toBeNull();
  });

  it('keeps no source id when the commit was of own notes', () => {
    expect(sourceChoiceAfterCommit(EMPTY_IMPORT_SOURCE_CHOICE, MINTED_SOURCE_ID).sourceId).toBeNull();
  });

  it('blocks Import while a source has no title', () => {
    expect(sourceChoiceCommitBlockReason({ ...EMPTY_IMPORT_SOURCE_CHOICE, importAsSource: true })).toBe(MISSING_SOURCE_TITLE_REASON);
    expect(sourceChoiceCommitBlockReason({ ...EMPTY_IMPORT_SOURCE_CHOICE, importAsSource: true, title: 'Chen' })).toBeNull();
    expect(sourceChoiceCommitBlockReason(EMPTY_IMPORT_SOURCE_CHOICE)).toBeNull();
  });
});
