import { describe, expect, it } from 'vitest';
import { $createParagraphNode, $createTextNode, $getRoot, $getSelection, $isRangeSelection, createEditor } from 'lexical';
import type { LexicalEditor } from 'lexical';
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
