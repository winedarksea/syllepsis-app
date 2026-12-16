import { describe, expect, it } from 'vitest';
import { importPreviewSummary, type ImportPreviewSummaryInput } from './importPreviewSummary';

const summary = (overrides: Partial<ImportPreviewSummaryInput>, destination: Partial<ImportPreviewSummaryInput['destination']> = {}) => (
  importPreviewSummary({
    readyCount: 3, detectedSectionCount: 0, possibleRepeatCount: 0, previousNoteTitle: null,
    destination: { placementMode: 'unsorted', placementCategory: '', keepAsReference: false, ...destination }, ...overrides,
  })
);

describe('importPreviewSummary', () => {
  it('names the destination each choice leads to', () => {
    expect(summary({})).toBe('3 notes ready. 0 detected sections. They wait in the Notebox for review.');
    expect(summary({ detectedSectionCount: 1 })).toContain('Text under a heading follows its section');
    expect(summary({}, { keepAsReference: true })).toContain('They stay outside the manuscript.');
    expect(summary({}, { placementMode: 'category', placementCategory: 'lab' })).toContain('They go to the start of #lab.');
    expect(summary({ previousNoteTitle: 'Setup' }, { placementMode: 'after_note' })).toContain('right after “Setup”.');
  });

  it('says what is still missing, and ignores a reference choice a placement overrides', () => {
    expect(summary({}, { placementMode: 'category', keepAsReference: true })).toContain('Choose their category.');
    expect(summary({}, { placementMode: 'after_note' })).toContain('Choose the note they follow.');
  });

  it('counts possible repeats', () => {
    expect(summary({ possibleRepeatCount: 1 })).toContain('1 note may already be in the book.');
  });
});
