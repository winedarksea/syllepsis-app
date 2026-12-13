import { describe, expect, it } from 'vitest';
import { localDateString } from './localDate';

describe('localDateString', () => {
  it('formats the local calendar day with zero-padded month and day', () => {
    expect(localDateString(new Date(2026, 0, 5, 23, 59))).toBe('2026-01-05');
    expect(localDateString(new Date(2026, 11, 31, 0, 1))).toBe('2026-12-31');
  });
});
