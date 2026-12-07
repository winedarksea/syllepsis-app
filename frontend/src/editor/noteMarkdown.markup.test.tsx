import { describe, expect, it } from 'vitest';
import { $createParagraphNode, $createTextNode, $getRoot, $getSelection, $isRangeSelection } from 'lexical';
import type { ParagraphNode, TextNode } from 'lexical';
import { $createLinkNode } from '@lexical/link';
import { $createPluginBlockNode } from './nodes/PluginBlockNode';
import { $importNoteMarkdown, noteMarkdownTransformers } from './noteMarkdown';
import { blockStructures, createNoteEditor, editAndReimportStructures, exportEditor, roundTrip } from './noteMarkdownTestHelpers';

/** Text shaped like markup that must stay plain paragraph text, with its escaped source. A pipe
 *  row needs a separator line or a table before it, so it has its own tests below. */
const MARKUP_SHAPED_TEXTS: Array<[string, string, string]> = [
  ['heading', '# not a heading', '\\# not a heading'],
  ['dash list', '- x', '\\- x'],
  ['plus list', '+ x', '\\+ x'],
  ['star list', '* x', '\\* x'],
  ['ordered list', '1. x', '1\\. x'],
  ['indented list', '  - x', '  \\- x'],
  ['quote', '> x', '\\> x'],
  ['code fence', '```', '\\```'],
  ['code fence with language', '```js', '\\```js'],
  ['link-shaped text', '[a](b)', '[a]\\(b)'],
];

function lastBlock(): ParagraphNode {
  return $getRoot().getLastChildOrThrow() as ParagraphNode;
}

describe('edited markup-shaped text stays plain text', () => {
  it.each(MARKUP_SHAPED_TEXTS)('at the start of an edited paragraph: %s', (_name, _text, escapedSource) => {
    const typed = ' typed';
    const { exported, editedStructures, reimportedStructures } = editAndReimportStructures(
      escapedSource,
      () => { lastBlock().append($createTextNode(typed)); },
    );
    expect(reimportedStructures).toEqual(editedStructures);
    expect(exported).toBe(escapedSource + typed);
  });

  it.each(MARKUP_SHAPED_TEXTS)('typed into a new paragraph: %s', (_name, text) => {
    const { editedStructures, reimportedStructures } = editAndReimportStructures('intro', () => {
      $getRoot().append($createParagraphNode().append($createTextNode(text)));
    });
    expect(reimportedStructures).toEqual(editedStructures);
  });

  it.each(MARKUP_SHAPED_TEXTS)('typed after Shift+Enter: %s', (_name, text, escapedSource) => {
    const { exported, editedStructures, reimportedStructures } = editAndReimportStructures('first line', () => {
      $getRoot().selectEnd();
      const selection = $getSelection();
      if (!$isRangeSelection(selection)) throw new Error('expected a range selection');
      selection.insertLineBreak();
      selection.insertText(text);
    });
    expect(editedStructures).toHaveLength(1);
    expect(reimportedStructures).toEqual(editedStructures);
    expect(exported).toBe(`first line\n${escapedSource}`);
  });

  it.each([
    ['bold', 'bold'],
    ['italic', 'italic'],
    ['strikethrough', 'strikethrough'],
    ['highlight', 'highlight'],
  ] as const)('%s link-shaped text stays text', (_name, format) => {
    const { exported, editedStructures, reimportedStructures } = editAndReimportStructures('intro', () => {
      $getRoot().append($createParagraphNode().append($createTextNode('[a](b)').toggleFormat(format)));
    });
    expect(reimportedStructures).toEqual(editedStructures);
    expect(exported).toContain('[a]\\(b)');
  });

  it('a list marker split across differently styled text nodes stays a paragraph', () => {
    const { exported, editedStructures, reimportedStructures } = editAndReimportStructures('intro', () => {
      $getRoot().append($createParagraphNode().append($createTextNode('1'), $createTextNode('. x').setStyle('color: red')));
    });
    expect(reimportedStructures).toEqual(editedStructures);
    expect(exported).toBe('intro\n\n1\\. x');
  });

  it.each(['a](b)', 'foo](bar', '[a](b c)'])('text that is not link-shaped is written as typed: %s', (text) => {
    const { exported, editedStructures, reimportedStructures } = editAndReimportStructures('intro', () => {
      $getRoot().append($createParagraphNode().append($createTextNode(text)));
    });
    expect(reimportedStructures).toEqual(editedStructures);
    expect(exported).toBe(`intro\n\n${text}`);
  });

  it('a pipe row alone is written as typed', () => {
    const { exported, editedStructures, reimportedStructures } = editAndReimportStructures('intro', () => {
      $getRoot().append($createParagraphNode().append($createTextNode('| a |')));
    });
    expect(reimportedStructures).toEqual(editedStructures);
    expect(exported).toBe('intro\n\n| a |');
  });

  it('an escaped pipe row edited without a separator line drops its escape', () => {
    const { exported, editedStructures, reimportedStructures } = editAndReimportStructures('\\| a |', () => {
      lastBlock().append($createTextNode(' b |'));
    });
    expect(reimportedStructures).toEqual(editedStructures);
    expect(exported).toBe('| a | b |');
  });

  it('a pipe row typed after Shift+Enter without a separator line is written as typed', () => {
    const { exported, editedStructures, reimportedStructures } = editAndReimportStructures('first line', () => {
      $getRoot().selectEnd();
      const selection = $getSelection();
      if (!$isRangeSelection(selection)) throw new Error('expected a range selection');
      selection.insertLineBreak();
      selection.insertText('| a |');
    });
    expect(reimportedStructures).toEqual(editedStructures);
    expect(exported).toBe('first line\n| a |');
  });

  it('a pipe row and separator typed as text stay text', () => {
    const { exported, editedStructures, reimportedStructures } = editAndReimportStructures('', () => {
      $getRoot().selectEnd();
      const selection = $getSelection();
      if (!$isRangeSelection(selection)) throw new Error('expected a range selection');
      selection.insertText('| a |');
      selection.insertLineBreak();
      selection.insertText('| --- |');
    });
    expect(reimportedStructures).toEqual(editedStructures);
    expect(exported).toBe('\\| a |\n| --- |');
  });

  it('a pipe table typed with Shift+Enter stays text', () => {
    const { editedStructures, reimportedStructures } = editAndReimportStructures('', () => {
      $getRoot().selectEnd();
      const selection = $getSelection();
      if (!$isRangeSelection(selection)) throw new Error('expected a range selection');
      selection.insertText('| a | b |');
      selection.insertLineBreak();
      selection.insertText('|---|---|');
    });
    expect(reimportedStructures).toEqual(editedStructures);
  });

  it('a tight paragraph after a table edited to a pipe row does not join the table', () => {
    const body = 'Intro\n| a | b |\n|---|---|\n| 1 | 2 |\ntext';
    const { exported, editedStructures, reimportedStructures } = editAndReimportStructures(body, () => {
      lastBlock().clear().append($createTextNode('|x|'));
    });
    expect(reimportedStructures).toEqual(editedStructures);
    expect(exported).toBe('Intro\n| a | b |\n|---|---|\n| 1 | 2 |\n\\|x|');
  });

  it('plain text without markup shapes is written as typed', () => {
    const { exported } = editAndReimportStructures('a', () => {
      $getRoot().append($createParagraphNode().append($createTextNode('#tag, -5 degrees, 1.5 km, a > b, [x] (y)')));
    });
    expect(exported).toBe('a\n\n#tag, -5 degrees, 1.5 km, a > b, [x] (y)');
  });
});

describe('the source memo keys on block structure', () => {
  it('a link made from link-shaped text is written as a link, not as the old escaped source', () => {
    const { exported, editedStructures, reimportedStructures } = editAndReimportStructures('[a]\\(b)', () => {
      lastBlock().clear().append($createLinkNode('b').append($createTextNode('a')));
    });
    expect(exported).toBe('[a](b)');
    expect(reimportedStructures).toEqual(editedStructures);
    expect(reimportedStructures[0]).toContain('"url":"b"');
  });

  it('a block edited back to its imported content writes its source again', () => {
    const editor = createNoteEditor();
    const transformers = noteMarkdownTransformers([]);
    editor.update(() => $importNoteMarkdown('see \\[x\\]', transformers), { discrete: true });
    const setText = (text: string) => { lastBlock().getFirstChildOrThrow<TextNode>().setTextContent(text); };
    editor.update(() => setText('see [x]!'), { discrete: true });
    expect(exportEditor(editor, transformers)).toBe('see [x]!');
    editor.update(() => setText('see [x]'), { discrete: true });
    expect(exportEditor(editor, transformers)).toBe('see \\[x\\]');
  });
});

describe('the source memo maps lines per block', () => {
  it.each([
    ['unclosed fence at the end', 'see \\[x\\]\n\n```js\ncode\n\n\n', 'see \\[x\\]\n\n```js\ncode\n```'],
    ['fence with a leading blank line', 'a \\[1\\]\n\n```\n\nx\n```\n\nb \\[2\\]', 'a \\[1\\]\n\n```\n\nx\n```\n\nb \\[2\\]'],
    ['fence with trailing blank lines', 'a \\[1\\]\n```\nx\n\n\n```\nb \\[2\\]', 'a \\[1\\]\n```\nx\n\n\n```\nb \\[2\\]'],
    ['two trailing blank lines', 'see \\[x\\]\n\n\n', 'see \\[x\\]\n\n\n'],
  ])('%s keeps the other blocks\' sources', (_name, body, expected) => {
    expect(roundTrip(body)).toBe(expected);
  });
});

describe('plugin fences holding backtick lines', () => {
  it('an edited plugin block with a fence-like code line gets a longer fence', () => {
    const editor = createNoteEditor();
    const transformers = noteMarkdownTransformers(['mermaid']);
    editor.update(() => {
      $getRoot().clear().append($createPluginBlockNode('mermaid', 'a\n```\nb\n  ````  '));
    }, { discrete: true });
    const exported = exportEditor(editor, transformers);
    expect(exported).toBe('`````mermaid\na\n```\nb\n  ````  \n`````');
    const reimported = createNoteEditor();
    reimported.update(() => $importNoteMarkdown(exported, transformers), { discrete: true });
    expect(blockStructures(reimported, ['mermaid'])).toEqual(blockStructures(editor, ['mermaid']));
    expect(roundTrip(exported, ['mermaid'])).toBe(exported);
  });

  it('a longer plugin fence is not closed by a shorter backtick line', () => {
    const body = '````mermaid\ngraph\n```\n````\nafter';
    expect(roundTrip(body, ['mermaid'])).toBe(body);
  });
});
