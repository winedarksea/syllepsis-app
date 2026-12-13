import { describe, expect, it } from 'vitest';
import { noteOutlineHeadings } from './noteOutline';

describe('noteOutlineHeadings', () => {
  it('lists ATX headings in order with levels and shared-rule slugs', () => {
    const outline = noteOutlineHeadings('# Journal\n\nIntro\n\n## Trial 14\ntext\n### Setup ##\n## Trial 14\n');
    expect(outline).toEqual([
      { level: 1, text: 'Journal', slug: 'journal', editModeSlug: 'journal' },
      { level: 2, text: 'Trial 14', slug: 'trial-14', editModeSlug: 'trial-14' },
      { level: 3, text: 'Setup', slug: 'setup', editModeSlug: 'setup' },
      { level: 2, text: 'Trial 14', slug: 'trial-14-2', editModeSlug: 'trial-14-2' },
    ]);
  });

  it('counts every heading the Read view renders, so repeat slugs match the rendered page', () => {
    // A quoted heading, a setext heading and a list-item heading all render as h-elements, so
    // they take part in repeat numbering: the outline's third entry is the rendered third one.
    const body = '> ## Trial 14\n\nTrial 14\n---\n\n- ## Trial 14\n\n## Trial 14\n';
    expect(noteOutlineHeadings(body)).toEqual([
      { level: 2, text: 'Trial 14', slug: 'trial-14', editModeSlug: null },
      { level: 2, text: 'Trial 14', slug: 'trial-14-2', editModeSlug: null },
      { level: 2, text: 'Trial 14', slug: 'trial-14-3', editModeSlug: null },
      { level: 2, text: 'Trial 14', slug: 'trial-14-4', editModeSlug: 'trial-14' },
    ]);
  });

  it('skips a heading in a %%comment%% inside a quote, and headings in indented code', () => {
    const body = '> %%\n> ## hidden\n> %%\n> ## Quoted\n\n    # indented code\n';
    expect(noteOutlineHeadings(body).map((heading) => heading.text)).toEqual(['Quoted']);
  });

  it('shows entities as the page does', () => {
    expect(noteOutlineHeadings('## R&amp;D &#35;2')[0].text).toBe('R&D #2');
  });

  it('skips headings inside code fences and %%comments%%', () => {
    const body = '```\n# not a heading\n```\n~~~~\n## nor this\n~~~~\n%%\n## hidden\n%%\n## Shown';
    expect(noteOutlineHeadings(body).map((heading) => heading.text)).toEqual(['Shown']);
  });

  it('slugs what the rendered heading shows: link text, not its destination', () => {
    const [heading] = noteOutlineHeadings('## See [the **method**](syllepsis://note/abc) ![img](x.png) <em>now</em>');
    expect(heading.text).toBe('See the method now');
    expect(heading.slug).toBe('see-method-now');
  });

  it('keeps snake_case underscores in the shown text and needs a space after the hashes', () => {
    expect(noteOutlineHeadings('#hashtag\n## snake_case name').map((heading) => heading.text)).toEqual(['snake_case name']);
  });

  it('gives an empty heading the empty-heading slug', () => {
    expect(noteOutlineHeadings('##\n## ???').map(({ text, slug }) => ({ text, slug }))).toEqual([
      { text: '', slug: 'section' },
      { text: '???', slug: 'section-2' },
    ]);
  });
});
