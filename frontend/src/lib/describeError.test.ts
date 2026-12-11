import { describe, expect, it } from 'vitest';
import { DESCRIBE_ERROR_CONFIG, describeError } from './describeError';

describe('describeError', () => {
  it('uses a short single-line string as the summary with no detail', () => {
    expect(describeError('Note not found')).toEqual({ summary: 'Note not found' });
  });

  it('summarises a multi-line string by its first line and keeps the full text as detail', () => {
    const raw = 'Sync failed\ncaused by: connection reset\n  at provider.rs:42';
    expect(describeError(raw)).toEqual({ summary: 'Sync failed', detail: raw });
  });

  it('skips leading blank lines', () => {
    expect(describeError('\n\n  Disk full  \nmore')).toEqual({ summary: 'Disk full', detail: 'Disk full  \nmore' });
  });

  it('reads Error objects and { message } objects', () => {
    expect(describeError(new Error('boom'))).toEqual({ summary: 'boom' });
    expect(describeError({ message: 'bridge failed', code: 7 })).toEqual({ summary: 'bridge failed' });
  });

  it('serialises unknown objects rather than hiding them', () => {
    expect(describeError({ code: 7 })).toEqual({ summary: '{"code":7}' });
    expect(describeError(42)).toEqual({ summary: '42' });
  });

  it('falls back to a generic summary for empty errors', () => {
    expect(describeError('')).toEqual({ summary: DESCRIBE_ERROR_CONFIG.emptyErrorSummary });
    expect(describeError(undefined)).toEqual({ summary: DESCRIBE_ERROR_CONFIG.emptyErrorSummary });
    expect(describeError(new Error('   '))).toEqual({ summary: DESCRIBE_ERROR_CONFIG.emptyErrorSummary });
  });

  it('caps a long first line and keeps the whole text as detail', () => {
    const long = 'x'.repeat(DESCRIBE_ERROR_CONFIG.summaryMaxCharacters * 2);
    const described = describeError(long);
    expect(described.summary.length).toBe(DESCRIBE_ERROR_CONFIG.summaryMaxCharacters);
    expect(described.summary.endsWith('…')).toBe(true);
    expect(described.detail).toBe(long);
  });
});
