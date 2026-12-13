import { describe, expect, it } from 'vitest';
import { mintUlid } from './mintUlid';

const ULID_PATTERN = /^[0-9abcdefghjkmnpqrstvwxyz]{26}$/;

describe('mintUlid', () => {
  it('mints 26 lowercase Crockford characters, distinct each time', () => {
    const first = mintUlid();
    const second = mintUlid();
    expect(first).toMatch(ULID_PATTERN);
    expect(second).toMatch(ULID_PATTERN);
    expect(first).not.toEqual(second);
  });

  it('encodes the timestamp in the first ten characters, so ids sort by time', () => {
    expect(mintUlid(0).slice(0, 10)).toBe('0000000000');
    // 2^48 - 1 is the largest ULID timestamp: every character is the top value.
    expect(mintUlid(2 ** 48 - 1).slice(0, 10)).toBe('7zzzzzzzzz');
    expect(mintUlid(1_000).slice(0, 10) < mintUlid(2_000).slice(0, 10)).toBe(true);
  });
});
