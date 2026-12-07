import { describe, expect, it } from 'vitest';
import { $createParagraphNode, $createTextNode, $getRoot, $getSelection, $isRangeSelection, createEditor } from 'lexical';
import type { LexicalEditor, ParagraphNode } from 'lexical';
import { HeadingNode, QuoteNode } from '@lexical/rich-text';
import { ListItemNode, ListNode } from '@lexical/list';
import { CodeHighlightNode, CodeNode } from '@lexical/code-core';
import { LinkNode } from '@lexical/link';
import { PipeTableNode } from './nodes/PipeTableNode';
import { PluginBlockNode } from './nodes/PluginBlockNode';
import { $exportNoteMarkdown, $importNoteMarkdown, noteMarkdownTransformers } from './noteMarkdown';

function createNoteEditor(): LexicalEditor {
  return createEditor({
    nodes: [HeadingNode, QuoteNode, ListNode, ListItemNode, CodeNode, CodeHighlightNode, LinkNode, PluginBlockNode, PipeTableNode],
    onError: (error) => { throw error; },
  });
}

function exportEditor(editor: LexicalEditor, transformers = noteMarkdownTransformers([])): string {
  let exported = '';
  editor.getEditorState().read(() => { exported = $exportNoteMarkdown(transformers); });
  return exported;
}

function roundTrip(markdown: string, pluginRenderLanguages: string[] = []): string {
  const editor = createNoteEditor();
  const transformers = noteMarkdownTransformers(pluginRenderLanguages);
  editor.update(() => $importNoteMarkdown(markdown, transformers), { discrete: true });
  return exportEditor(editor, transformers);
}

/** Types `typed` at the end of a note holding `initial`, via the selection API the Enter and
 *  Shift+Enter commands call. */
function typeAtEnd(initial: string, actions: Array<'paragraph' | 'line-break' | string>): string {
  const editor = createNoteEditor();
  const transformers = noteMarkdownTransformers([]);
  editor.update(() => {
    $importNoteMarkdown(initial, transformers);
    $getRoot().selectEnd();
    for (const action of actions) {
      const selection = $getSelection();
      if (!$isRangeSelection(selection)) throw new Error('expected a range selection');
      if (action === 'paragraph') selection.insertParagraph();
      else if (action === 'line-break') selection.insertLineBreak();
      else selection.insertText(action);
    }
  }, { discrete: true });
  return exportEditor(editor, transformers);
}

describe('note markdown round trip', () => {
  it('keeps a pipe table with escaped pipes and formatting characters verbatim', () => {
    const body = [
      'Intro paragraph',
      '',
      '| Name | Value_x | Note |',
      '| :--- | ---: | --- |',
      '| **bold** | 2 * 3 | \\| escaped |',
      '| _it_ | `code` | [link](http://x.y) |',
      '',
      'Trailing paragraph',
    ].join('\n');
    expect(roundTrip(body)).toBe(body);
  });

  it('keeps blank lines between blocks', () => {
    const body = '# Title\n\nPara one line\nline two\n\n\nAfter two blanks\n- item 1\n- item 2\n\n> quote';
    expect(roundTrip(body)).toBe(body);
  });

  it('leaves a pipe line without a separator row as ordinary text', () => {
    const body = '| not a table |\nnext line';
    expect(roundTrip(body)).toBe(body);
  });

  it('ends a table at the first line that is not a pipe row', () => {
    const body = '| a | b |\n|---|---|\n| 1 | 2 |\nplain text after';
    expect(roundTrip(body)).toBe(body);
  });
});

describe('note markdown byte-exact round trips', () => {
  const bodies: Array<[string, string]> = [
    ['heading then paragraph', '# H\nPara'],
    ['list then paragraph', '- a\n- b\ntext'],
    ['quote then paragraph', '> q\ntext'],
    ['soft-wrapped lines', 'a\nb'],
    ['one blank line', 'a\n\nb'],
    ['two blank lines', 'a\n\n\nb'],
    ['leading newline', '\nx'],
    ['leading blank lines', '\n\nx\ny'],
    ['empty note', ''],
    ['only newlines', '\n\n'],
    ['trailing newline', 'x\n'],
    ['trailing blank lines', 'x\n\n\n'],
    ['plain special characters', 'snake_case and 2 * 3'],
    ['tilde and backtick alone', 'about ~5 km, a ` tick'],
    ['whitespace-only line', 'a\n  \nb'],
    ['formatting', 'some **bold** and *it* and `code`, snake_case'],
    ['underscores around bold', 'a_b **c** d_e'],
    ['escaped literal stars', 'a \\*literal\\* star'],
    ['code fence', '```js\nconst a_b = 2 * 3;\n\nmore\n```\ntext'],
    ['code fence after blank line', 'intro\n\n```\nx\n```\n\nafter'],
    ['list separated by blank line', '- a\n\n- b'],
    ['table', 'Intro\n| a | b |\n|---|---|\n| 1_x | 2 * 3 |\nafter'],
    ['headings stacked', '# One\n## Two\nbody\n\n### Three'],
  ];
  it.each(bodies)('%s', (_name, body) => {
    expect(roundTrip(body)).toBe(body);
  });

  it('keeps plugin blocks', () => {
    const body = 'Before\n```mermaid\ngraph TD;\n  A-->B\n\n```\nAfter\n\n```mermaid\nx\n```';
    expect(roundTrip(body, ['mermaid'])).toBe(body);
  });

  it.each([
    ['one blank line', '```mermaid\n\n```'],
    ['no lines', '```mermaid\n```'],
    ['blank line between paragraphs', 'a\n\n```mermaid\n\n```\n\nb'],
  ])('keeps a plugin fence holding %s', (_name, body) => {
    expect(roundTrip(body, ['mermaid'])).toBe(body);
  });

  it('closes an unclosed plugin fence at the end without adding a blank code line', () => {
    expect(roundTrip('```mermaid\ngraph\n', ['mermaid'])).toBe('```mermaid\ngraph\n```');
    expect(roundTrip('```mermaid\ngraph\n\n\n', ['mermaid'])).toBe('```mermaid\ngraph\n```');
  });

  it('keeps a real plugin fence in place after an escaped fence-like line', () => {
    const body = '\\```mermaid\nliteral\n\n```mermaid\ngraph\n```\n\nafter';
    const editor = createNoteEditor();
    const transformers = noteMarkdownTransformers(['mermaid']);
    editor.update(() => $importNoteMarkdown(body, transformers), { discrete: true });
    editor.getEditorState().read(() => {
      expect($getRoot().getChildren().map((block) => block.getType())).toEqual(['paragraph', 'plugin-block', 'paragraph']);
      expect($getRoot().getFirstChildOrThrow().getTextContent()).toBe('```mermaid\nliteral');
    });
    expect(exportEditor(editor, transformers)).toBe(body);
  });
});

/** Imports `markdown`, lets `edit` change the editor, and returns the export and the editor
 *  text it re-imports to next to the edited editor text. */
function editAndReimport(markdown: string, edit: () => void) {
  const editor = createNoteEditor();
  const transformers = noteMarkdownTransformers([]);
  editor.update(() => { $importNoteMarkdown(markdown, transformers); edit(); }, { discrete: true });
  const exported = exportEditor(editor, transformers);
  const editedText = editor.getEditorState().read(() => $getRoot().getTextContent());
  const reimported = createNoteEditor();
  reimported.update(() => $importNoteMarkdown(exported, transformers), { discrete: true });
  const reimportedText = reimported.getEditorState().read(() => $getRoot().getTextContent());
  return { exported, editedText, reimportedText };
}

function appendToFirstBlock(text: string) {
  return () => { ($getRoot().getFirstChildOrThrow() as ParagraphNode).append($createTextNode(text)); };
}

describe('note markdown backslashes and character references', () => {
  // Lexical's import drops a backslash before ASCII punctuation and decodes `&#NN;`.
  it.each([
    ['escaped brackets and doubled backslash', 'Use \\[1\\] and C:\\\\share'],
    ['backslash before a letter', 'C:\\path\\to'],
    ['trailing backslash', 'ends with \\'],
    ['trailing backslash before a soft line break', 'a\\\nb'],
    ['legacy escaped underscore', 'snake\\_case'],
    ['escaped hash at the line start', '\\# not a heading'],
    ['renumbered list', '1. a\n1. b'],
    ['escaped list in a longer note', '# T\n\nsee \\[x\\]\n\n1. a\n1. b\n\nend'],
  ])('keeps the source of an unedited block: %s', (_name, body) => {
    expect(roundTrip(body)).toBe(body);
  });

  it.each([
    ['escaped brackets', 'Use \\[1\\] and C:\\\\share'],
    ['backslash before punctuation', 'a \\\\[b and \\\\\\\\ two'],
    ['backslash before a letter', 'C:\\path'],
    ['trailing backslash', 'dir\\'],
    ['literal character reference', 'write &#38;#32; for a space'],
    ['backslash before a star', 'a \\\\\\* b'],
  ])('an edited block re-imports to the same text: %s', (_name, body) => {
    const { exported, editedText, reimportedText } = editAndReimport(body, appendToFirstBlock(' edited'));
    expect(reimportedText).toBe(editedText);
    expect(roundTrip(exported)).toBe(exported);
  });

  function exportTypedParagraph(parts: Array<{ text: string; bold?: boolean; code?: boolean }>): string {
    const editor = createNoteEditor();
    editor.update(() => {
      const paragraph = $createParagraphNode();
      for (const part of parts) {
        const textNode = $createTextNode(part.text);
        if (part.bold) textNode.toggleFormat('bold');
        if (part.code) textNode.toggleFormat('code');
        paragraph.append(textNode);
      }
      $getRoot().clear().append(paragraph);
    }, { discrete: true });
    return exportEditor(editor);
  }

  function reimportedText(markdown: string): string {
    const editor = createNoteEditor();
    editor.update(() => $importNoteMarkdown(markdown, noteMarkdownTransformers([])), { discrete: true });
    return editor.getEditorState().read(() => $getRoot().getTextContent());
  }

  const typedText = 'C:\\share\\[1] \\\\ &#32; \\* end\\';

  it('doubles a typed backslash only before punctuation and encodes a literal &#NN;', () => {
    const exported = exportTypedParagraph([{ text: typedText }]);
    expect(exported).toBe('C:\\share\\\\[1] \\\\\\ &#38;#32; \\\\* end\\');
    expect(reimportedText(exported)).toBe(typedText);
  });

  // Lexical unescapes some nodes twice (text before a format, a format at the line start) and
  // inline code at the line start once; the protection level per node follows that.
  it.each([
    ['text before bold', [{ text: typedText }, { text: 'bold \\[x\\', bold: true }, { text: 'tail\\' }]],
    ['bold at the line start', [{ text: '\\[b\\', bold: true }, { text: ' after \\[' }]],
    ['text between formats', [{ text: 'x ' }, { text: 'a', bold: true }, { text: ' \\[ &#32; ' }, { text: 'b', bold: true }, { text: ' \\]' }]],
    ['inline code at the line start', [{ text: 'c\\[d', code: true }, { text: ' \\[' }]],
    ['inline code later in the line', [{ text: 'x ' }, { text: 'c\\[d', code: true }, { text: ' \\[' }]],
  ])('typed backslashes re-import exactly: %s', (_name, parts) => {
    const exported = exportTypedParagraph(parts);
    expect(reimportedText(exported)).toBe(parts.map((part) => part.text).join(''));
  });

  it('writes an edited block canonically, keeping its text', () => {
    const { exported } = editAndReimport('Use \\[1\\] and C:\\\\share', appendToFirstBlock('!'));
    expect(exported).toBe('Use [1] and C:\\share!');
  });

  it('keeps the source of unedited blocks next to an edited one', () => {
    const { exported } = editAndReimport('first\n\nsee \\[x\\]', appendToFirstBlock(' edited'));
    expect(exported).toBe('first edited\n\nsee \\[x\\]');
  });
});

describe('note markdown escaping', () => {
  it('does not escape plain characters that cannot become markup', () => {
    expect(roundTrip('snake_case and 2 * 3')).toBe('snake_case and 2 * 3');
  });

  it('escapes literal markup characters that would otherwise re-import as formatting', () => {
    const editor = createNoteEditor();
    editor.update(() => {
      const paragraph = $createParagraphNode();
      paragraph.append($createTextNode('a *literal* star and snake_case'));
      $getRoot().clear().append(paragraph);
    }, { discrete: true });
    const exported = exportEditor(editor);
    expect(exported).toBe('a \\*literal\\* star and snake_case');
    expect(roundTrip(exported)).toBe(exported);
    const reimported = createNoteEditor();
    reimported.update(() => $importNoteMarkdown(exported, noteMarkdownTransformers([])), { discrete: true });
    reimported.getEditorState().read(() => {
      expect($getRoot().getTextContent()).toBe('a *literal* star and snake_case');
    });
  });
});

describe('note editor keys', () => {
  it('Enter writes a blank line', () => {
    expect(typeAtEnd('a', ['paragraph', 'b'])).toBe('a\n\nb');
  });

  it('Shift+Enter writes a single newline', () => {
    expect(typeAtEnd('a', ['line-break', 'b'])).toBe('a\nb');
  });

  it('a paragraph added between two tight blocks gets blank lines on both sides', () => {
    const editor = createNoteEditor();
    const transformers = noteMarkdownTransformers([]);
    editor.update(() => {
      $importNoteMarkdown('# H\nPara', transformers);
      const heading = $getRoot().getFirstChildOrThrow();
      heading.insertAfter($createParagraphNode().append($createTextNode('x')));
    }, { discrete: true });
    expect(exportEditor(editor, transformers)).toBe('# H\n\nx\n\nPara');
  });

  // The editor then shows list, empty paragraph, text; the stored text re-imports to exactly that.
  it('Enter at the start of a tight block stores the empty paragraph it shows', () => {
    const editor = createNoteEditor();
    const transformers = noteMarkdownTransformers([]);
    editor.update(() => {
      $importNoteMarkdown('- a\ntext', transformers);
      $getRoot().getLastChildOrThrow().selectStart();
      const selection = $getSelection();
      if (!$isRangeSelection(selection)) throw new Error('expected a range selection');
      selection.insertParagraph();
    }, { discrete: true });
    expect(exportEditor(editor, transformers)).toBe('- a\n\n\ntext');
    expect(roundTrip('- a\n\n\ntext')).toBe('- a\n\n\ntext');
  });

  it('Enter after a soft-wrapped paragraph keeps the existing newline', () => {
    expect(typeAtEnd('a\nb', ['paragraph', 'c'])).toBe('a\nb\n\nc');
  });
});
