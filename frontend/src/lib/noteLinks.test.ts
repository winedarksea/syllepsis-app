import { marked } from 'marked';
import { describe, expect, it } from 'vitest';
import {
  buildNoteLinkUrl, headingSlug, noteLinkMarkdown, parseNoteLinkUrl, ulidTail, uniqueHeadingSlugs,
} from './noteLinks';
// Shared with crates/syllepsis-core/src/note_links/shared_vector_tests.rs.
import vectors from './noteLinkTestVectors.json';

describe('note links mirror the Rust rules (shared vectors)', () => {
  it.each(vectors.headingSlug)('slugs heading "$text" as "$slug"', ({ text, slug }) => {
    expect(headingSlug(text)).toBe(slug);
  });

  it.each(vectors.uniqueHeadingSlugs)('numbers repeated headings $headings', ({ headings, slugs }) => {
    expect(uniqueHeadingSlugs(headings)).toEqual(slugs);
  });

  it.each(vectors.buildNoteLinkUrl)('builds $url', ({ noteId, headingSlug: slug, url }) => {
    expect(buildNoteLinkUrl(noteId, slug)).toBe(url);
  });

  it.each(vectors.parseNoteLinkUrl)('parses $url', ({ url, parsed }) => {
    expect(parseNoteLinkUrl(url)).toEqual(parsed);
  });

  it.each(vectors.noteLinkMarkdown)('writes the markdown link for $noteId', ({ linkText, noteId, headingSlug: slug, markdown }) => {
    expect(noteLinkMarkdown(linkText, noteId, slug)).toBe(markdown);
  });

  it.each(vectors.ulidTail)('takes the ulid tail of $noteRef', ({ noteRef, ulid }) => {
    expect(ulidTail(noteRef)).toBe(ulid);
  });
});

describe('a backtick in link text', () => {
  it.each([
    ['The ` mark', 'and `code` after'],
    ['Use `x` now', 'and ` after'],
    ['``', 'and `` after'],
  ])('%j stays one link when a backtick follows it', (linkText, textAfter) => {
    const links: [string, string][] = [];
    marked.walkTokens(marked.lexer(`On ${noteLinkMarkdown(linkText, 'n1')} ${textAfter}`), (token) => {
      if (token.type === 'link') links.push([token.href, (token.tokens ?? []).map((child) => 'text' in child ? child.text : '').join('')]);
    });
    expect(links).toEqual([['syllepsis://note/n1', linkText]]);
  });
});
