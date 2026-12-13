import { describe, expect, it } from 'vitest';
import { noteOutgoingLinks, noteReferenceUlid } from './noteOutgoingLinks';

const ULID_A = '01jh5k3q2x9y8w7v6t5s4r3q2p';
const ULID_B = '01jh5k3q2x9y8w7v6t5s4r3q2q';

describe('noteReferenceUlid', () => {
  it('reads the lowercase ulid tail of full ids and bare ulids', () => {
    expect(noteReferenceUlid(`note-trial-14-${ULID_A.toUpperCase()}`)).toBe(ULID_A);
    expect(noteReferenceUlid(ULID_A)).toBe(ULID_A);
  });

  it('rejects tokens that name no note', () => {
    expect(noteReferenceUlid('alice')).toBeNull();
    expect(noteReferenceUlid('8zzzzzzzzzzzzzzzzzzzzzzzzz')).toBeNull();
    expect(noteReferenceUlid('01jh5k3q2x9y8w7v6t5s4r3qil')).toBeNull();
  });
});

describe('noteOutgoingLinks', () => {
  it('lists note links with their text and heading, once per target', () => {
    const body = `See [Method](syllepsis://note/note-method-${ULID_A}#setup) and [again](syllepsis://note/${ULID_A}).`
      + ` Also [\\[draft\\] plan](<syllepsis://note/note-plan-${ULID_B}>).`;
    expect(noteOutgoingLinks(body)).toEqual([
      { noteRef: `note-method-${ULID_A}`, targetUlid: ULID_A, linkText: 'Method', headingSlug: 'setup' },
      { noteRef: `note-plan-${ULID_B}`, targetUlid: ULID_B, linkText: '[draft] plan', headingSlug: null },
    ]);
  });

  it('counts legacy mentions that name a note, but not people, emails or code', () => {
    const body = `@note-old-${ULID_B} met @alice at me@${ULID_A}\n\`@${ULID_A}\`\n\`\`\`\n@${ULID_A}\n\`\`\``;
    expect(noteOutgoingLinks(body)).toEqual([
      { noteRef: `note-old-${ULID_B}`, targetUlid: ULID_B, linkText: null, headingSlug: null },
    ]);
  });

  it('ignores web links, images and links inside code', () => {
    const body = `[site](https://example.com) ![pic](syllepsis://note/${ULID_A}) \`[x](syllepsis://note/${ULID_B})\``;
    expect(noteOutgoingLinks(body)).toEqual([]);
  });

  it('still lists a link whose id is malformed, so the writer can find it', () => {
    expect(noteOutgoingLinks('[old](syllepsis://note/note-old-01JF0003)')).toEqual([
      { noteRef: 'note-old-01JF0003', targetUlid: '01jf0003', linkText: 'old', headingSlug: null },
    ]);
  });

  it('does not read a mention inside link text', () => {
    expect(noteOutgoingLinks(`[about @${ULID_A}](https://example.com)`)).toEqual([]);
  });

  it('ignores links and mentions in indented code and HTML, as core does', () => {
    const body = `Intro.\n\n    [x](syllepsis://note/${ULID_A}) @${ULID_B}\n\n<div>@${ULID_B}</div>\n`;
    expect(noteOutgoingLinks(body)).toEqual([]);
  });

  it('reads autolinks, reference links and links in table cells, in document order', () => {
    const body = `| see |\n|---|\n| [cell](syllepsis://note/${ULID_B}) |\n\n<syllepsis://note/n-${ULID_A}> [ref][m]\n\n`
      + `[m]: syllepsis://note/n-${ULID_A}\n`;
    expect(noteOutgoingLinks(body)).toEqual([
      { noteRef: ULID_B, targetUlid: ULID_B, linkText: 'cell', headingSlug: null },
      { noteRef: `n-${ULID_A}`, targetUlid: ULID_A, linkText: `syllepsis://note/n-${ULID_A}`, headingSlug: null },
    ]);
  });
});
