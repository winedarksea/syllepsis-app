import { describe, expect, it } from 'vitest';
import { $createParagraphNode, $createTextNode, $getRoot, type LexicalEditor } from 'lexical';
import { $createLinkNode, $isLinkNode } from '@lexical/link';
import { noteLinkMarkdown } from '../lib/noteLinks';
import { $importNoteMarkdown, noteMarkdownTransformers } from './noteMarkdown';
import { createNoteEditor, exportEditor, roundTrip } from './noteMarkdownTestHelpers';

const NOTE_URL = 'syllepsis://note/n1';

function editorWithLink(linkText: string): LexicalEditor {
  const editor = createNoteEditor();
  editor.update(() => {
    const link = $createLinkNode(NOTE_URL);
    link.append($createTextNode(linkText));
    $getRoot().clear().append($createParagraphNode().append($createTextNode('See '), link, $createTextNode(' now')));
  }, { discrete: true });
  return editor;
}

/** The text of each link after importing `markdown`, with its URL. */
function importedLinks(markdown: string): { text: string; url: string }[] {
  const editor = createNoteEditor();
  editor.update(() => $importNoteMarkdown(markdown, noteMarkdownTransformers([])), { discrete: true });
  return editor.getEditorState().read(() => $getRoot().getAllTextNodes()
    .flatMap((node) => {
      const parent = node.getParent();
      return $isLinkNode(parent) ? [{ text: node.getTextContent(), url: parent.getURL() }] : [];
    }));
}

describe('note link text on export', () => {
  it.each([
    ['Plan]', 'See [Plan\\]](syllepsis://note/n1) now'],
    ['a[b', 'See [a\\[b](syllepsis://note/n1) now'],
    ['x [y] z', 'See [x \\[y\\] z](syllepsis://note/n1) now'],
    ['q]](r', 'See [q\\]\\](r](syllepsis://note/n1) now'],
    ['The ` mark', 'See [The \\` mark](syllepsis://note/n1) now'],
    ['Use `x`', 'See [Use \\`x\\`](syllepsis://note/n1) now'],
  ])('escapes the brackets and backticks of %j so it stays one link', (linkText, expectedMarkdown) => {
    const exported = exportEditor(editorWithLink(linkText));
    expect(exported).toBe(expectedMarkdown);
    expect(importedLinks(exported)).toEqual([{ text: linkText, url: NOTE_URL }]);
  });

  it('escapes a backtick once in formatted link text', () => {
    const editor = editorWithLink('The ` mark');
    editor.update(() => { $getRoot().getAllTextNodes()[1].setFormat('bold'); }, { discrete: true });
    expect(exportEditor(editor)).toBe('See [**The \\` mark**](syllepsis://note/n1) now');
  });

  it('keeps a title\'s backtick escaped when text with another one is typed after the link', () => {
    const editor = createNoteEditor();
    editor.update(() => {
      $importNoteMarkdown(`On ${noteLinkMarkdown('The ` mark', 'n1')}: `, noteMarkdownTransformers([]));
      $getRoot().getLastDescendant()!.insertAfter($createTextNode('press ` twice'));
    }, { discrete: true });
    expect(exportEditor(editor)).toBe('On [The \\` mark](syllepsis://note/n1): press ` twice');
  });

  it('keeps a backslash in link text', () => {
    const exported = exportEditor(editorWithLink('a\\]b'));
    expect(importedLinks(exported)).toEqual([{ text: 'a\\]b', url: NOTE_URL }]);
  });

  it('leaves link text without brackets as it was', () => {
    expect(exportEditor(editorWithLink('Response method'))).toBe('See [Response method](syllepsis://note/n1) now');
  });
});

describe('note link import', () => {
  it('still reads balanced bare brackets, as older saves wrote them', () => {
    expect(importedLinks('See [x [y] z](syllepsis://note/n1) now')).toEqual([{ text: 'x [y] z', url: NOTE_URL }]);
  });

  it('reads two links on a line as two links', () => {
    expect(importedLinks('[a](syllepsis://note/n1) and [b](syllepsis://note/n2)')).toEqual([
      { text: 'a', url: NOTE_URL },
      { text: 'b', url: 'syllepsis://note/n2' },
    ]);
  });

  it('an unedited saved link comes back byte for byte', () => {
    const markdown = 'See [Plan\\]](syllepsis://note/n1) now';
    expect(roundTrip(markdown)).toBe(markdown);
  });
});
