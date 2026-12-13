import { describe, expect, it } from 'vitest';
import {
  EXTRACT_PREVIEW_CONTEXT_CHARS, SUGGESTED_TITLE_MAX_CHARS, UNTITLED_SOURCE_EXTRACT_TITLE, extractFallbackTitle,
  extractPreview, splitPreview, suggestedTitleFromText,
} from './noteStructurePreview';

describe('noteStructurePreview', () => {
  it('names an untitled extract with the fixed label, without a leading space, like core', () => {
    expect(extractFallbackTitle('  ')).toBe(UNTITLED_SOURCE_EXTRACT_TITLE);
    expect(extractFallbackTitle(' Journal ')).toBe('Journal (extract)');
  });

  it('trims whitespace at a split like core', () => {
    expect(splitPreview('head.\n\n# Tail', 'head.\n\n'.length)).toEqual({ first: 'head.', second: '# Tail' });
  });

  it('moves the selection without its surrounding whitespace, which stays around the link', () => {
    const body = 'Before.\n\n## Moved\n\nText.\n\nAfter.';
    const selectionStart = 'Before.'.length;
    const selectionEnd = body.length - 'After.'.length;
    const preview = extractPreview(body, { start: selectionStart, end: selectionEnd });
    expect(preview.movedText).toBe('## Moved\n\nText.');
    expect(preview.textBeforeLink).toBe('Before.\n\n');
    expect(preview.textAfterLink).toBe('\n\nAfter.');
    // Nothing is lost: before + moved + after is the original.
    expect(body.slice(0, preview.movedRange.start) + preview.movedText + body.slice(preview.movedRange.end)).toBe(body);
  });

  it('shortens long context around the link for display', () => {
    const longText = 'x'.repeat(EXTRACT_PREVIEW_CONTEXT_CHARS * 2);
    const body = `${longText}MOVED${longText}`;
    const preview = extractPreview(body, { start: longText.length, end: longText.length + 'MOVED'.length });
    expect(preview.textBeforeLink.length).toBe(EXTRACT_PREVIEW_CONTEXT_CHARS + 1);
    expect(preview.textAfterLink.endsWith('…')).toBe(true);
  });

  it('suggests a title from the first line without its heading or list marker', () => {
    expect(suggestedTitleFromText('\n## Trial 14\n\nAngle.')).toBe('Trial 14');
    expect(suggestedTitleFromText('- a list item')).toBe('a list item');
    expect(suggestedTitleFromText('y'.repeat(SUGGESTED_TITLE_MAX_CHARS + 10))).toHaveLength(SUGGESTED_TITLE_MAX_CHARS + 1);
  });
});
