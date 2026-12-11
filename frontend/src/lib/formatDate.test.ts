import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const NEGATIVE_OFFSET_TIME_ZONE = 'America/Los_Angeles';

// The module builds its formatters at load, so it is re-imported after TZ is set.
async function loadFormatDateIn(timeZone: string) {
  vi.stubEnv('TZ', timeZone);
  vi.resetModules();
  return import('./formatDate');
}

afterEach(() => {
  vi.unstubAllEnvs();
  vi.useRealTimers();
});

describe('formatListDate', () => {
  it('keeps a calendar date on its own day in a negative-offset time zone', async () => {
    const { formatListDate } = await loadFormatDateIn(NEGATIVE_OFFSET_TIME_ZONE);
    const expected = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeZone: 'UTC' })
      .format(Date.UTC(2026, 10, 21));
    const naiveLocal = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium' }).format(Date.parse('2026-11-21'));
    // Guards the test itself: the local zone really would shift this date back a day.
    expect(naiveLocal).not.toBe(expected);
    expect(formatListDate('2026-11-21')).toBe(expected);
  });

  it('formats timestamps in local time', async () => {
    const { formatListDate } = await loadFormatDateIn(NEGATIVE_OFFSET_TIME_ZONE);
    // 03:00 UTC on the 21st is still the 20th in Los Angeles.
    const expected = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium' }).format(new Date(2026, 10, 20, 12));
    expect(formatListDate('2026-11-21T03:00:00Z')).toBe(expected);
  });

  it('is null for missing or unparseable values', async () => {
    const { formatListDate } = await import('./formatDate');
    expect(formatListDate(undefined)).toBeNull();
    expect(formatListDate('')).toBeNull();
    expect(formatListDate('not a date')).toBeNull();
  });
});

describe('formatRelativeTime', () => {
  const NOW = Date.UTC(2026, 11, 11, 12, 0, 0);
  const SECOND = 1000;
  const MINUTE = 60 * SECOND;
  const HOUR = 60 * MINUTE;
  const DAY = 24 * HOUR;

  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(NOW);
  });

  it.each([
    [0, 'just now'],
    [59 * SECOND, 'just now'],
    [60 * SECOND, '1m ago'],
    [59 * MINUTE + 59 * SECOND, '59m ago'],
    [HOUR, '1h ago'],
    [47 * HOUR + 59 * MINUTE, '47h ago'],
    [48 * HOUR, '2d ago'],
    [29 * DAY, '29d ago'],
  ])('%i ms ago → %s', async (ageMilliseconds, expected) => {
    const { formatRelativeTime } = await import('./formatDate');
    expect(formatRelativeTime(new Date(NOW - ageMilliseconds).toISOString())).toBe(expected);
    expect(formatRelativeTime(NOW - ageMilliseconds)).toBe(expected);
  });

  it('switches to the list date from 30 days on', async () => {
    const { formatListDate, formatRelativeTime } = await import('./formatDate');
    const old = NOW - 30 * DAY;
    expect(formatRelativeTime(old)).toBe(formatListDate(old));
  });

  it('reads future times as just now and returns unparseable strings unchanged', async () => {
    const { formatRelativeTime } = await import('./formatDate');
    expect(formatRelativeTime(NOW + HOUR)).toBe('just now');
    expect(formatRelativeTime('garbage')).toBe('garbage');
  });
});
