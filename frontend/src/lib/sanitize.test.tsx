import { describe, expect, it } from 'vitest';
import { sanitizeNoteHtml, sanitizePluginHtml } from './sanitize';

describe('sanitizeNoteHtml link schemes', () => {
  it('keeps syllepsis note links so read mode can navigate between notes', () => {
    const clean = sanitizeNoteHtml('<a href="syllepsis://note/abc-123">x</a>');
    expect(clean).toContain('href="syllepsis://note/abc-123"');
  });

  it('keeps ordinary web, mail, relative and fragment links', () => {
    expect(sanitizeNoteHtml('<a href="https://example.com">x</a>')).toContain('href="https://example.com"');
    expect(sanitizeNoteHtml('<a href="mailto:a@b.c">x</a>')).toContain('href="mailto:a@b.c"');
    expect(sanitizeNoteHtml('<a href="other.md">x</a>')).toContain('href="other.md"');
    expect(sanitizeNoteHtml('<a href="#section">x</a>')).toContain('href="#section"');
  });

  it('still strips javascript: and data: link targets', () => {
    expect(sanitizeNoteHtml('<a href="javascript:alert(1)">x</a>')).not.toContain('javascript:');
    expect(sanitizeNoteHtml('<a href="JaVaScRiPt:alert(1)">x</a>')).not.toContain('alert');
    expect(sanitizeNoteHtml('<a href="data:text/html,hi">x</a>')).not.toContain('data:');
  });

  it('does not treat a lookalike scheme prefix as syllepsis', () => {
    expect(sanitizeNoteHtml('<a href="syllepsisx:foo">x</a>')).not.toContain('syllepsisx:');
  });
});

describe('sanitizeNoteHtml task lists', () => {
  it('keeps the disabled checkboxes the backend renders for task list items', () => {
    const clean = sanitizeNoteHtml('<ul><li><input disabled="" type="checkbox" checked=""/>\ndone</li></ul>');
    const item = document.createElement('div');
    item.innerHTML = clean;
    const checkbox = item.querySelector('input[type="checkbox"]') as HTMLInputElement | null;
    expect(checkbox?.disabled).toBe(true);
    expect(checkbox?.checked).toBe(true);
  });
});

describe('sanitizePluginHtml link schemes', () => {
  it('strips syllepsis note links from untrusted plugin output', () => {
    expect(sanitizePluginHtml('<a href="syllepsis://note/abc-123">see</a>')).not.toContain('syllepsis:');
  });

  it('keeps ordinary web links and still strips javascript: targets', () => {
    expect(sanitizePluginHtml('<a href="https://example.com">x</a>')).toContain('href="https://example.com"');
    expect(sanitizePluginHtml('<a href="javascript:alert(1)">x</a>')).not.toContain('javascript:');
  });
});
