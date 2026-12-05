import { describe, expect, it } from 'vitest';
import { sanitizeHtml } from './sanitize';

describe('sanitizeHtml link schemes', () => {
  it('keeps syllepsis note links so read mode can navigate between notes', () => {
    const clean = sanitizeHtml('<a href="syllepsis://note/abc-123">x</a>');
    expect(clean).toContain('href="syllepsis://note/abc-123"');
  });

  it('keeps ordinary web, mail, relative and fragment links', () => {
    expect(sanitizeHtml('<a href="https://example.com">x</a>')).toContain('href="https://example.com"');
    expect(sanitizeHtml('<a href="mailto:a@b.c">x</a>')).toContain('href="mailto:a@b.c"');
    expect(sanitizeHtml('<a href="other.md">x</a>')).toContain('href="other.md"');
    expect(sanitizeHtml('<a href="#section">x</a>')).toContain('href="#section"');
  });

  it('still strips javascript: and data: link targets', () => {
    expect(sanitizeHtml('<a href="javascript:alert(1)">x</a>')).not.toContain('javascript:');
    expect(sanitizeHtml('<a href="JaVaScRiPt:alert(1)">x</a>')).not.toContain('alert');
    expect(sanitizeHtml('<a href="data:text/html,hi">x</a>')).not.toContain('data:');
  });

  it('does not treat a lookalike scheme prefix as syllepsis', () => {
    expect(sanitizeHtml('<a href="syllepsisx:foo">x</a>')).not.toContain('syllepsisx:');
  });
});
