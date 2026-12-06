import { describe, expect, it } from 'vitest';
import { createEditor } from 'lexical';
import { HeadingNode, QuoteNode } from '@lexical/rich-text';
import { ListItemNode, ListNode } from '@lexical/list';
import { CodeHighlightNode, CodeNode } from '@lexical/code-core';
import { LinkNode } from '@lexical/link';
import { PipeTableNode } from './nodes/PipeTableNode';
import { PluginBlockNode } from './nodes/PluginBlockNode';
import { $exportNoteMarkdown, $importNoteMarkdown, noteMarkdownTransformers } from './noteMarkdown';

function roundTrip(markdown: string): string {
  const editor = createEditor({
    nodes: [HeadingNode, QuoteNode, ListNode, ListItemNode, CodeNode, CodeHighlightNode, LinkNode, PluginBlockNode, PipeTableNode],
    onError: (error) => { throw error; },
  });
  const transformers = noteMarkdownTransformers([]);
  editor.update(() => $importNoteMarkdown(markdown, transformers), { discrete: true });
  let exported = '';
  editor.getEditorState().read(() => { exported = $exportNoteMarkdown(transformers); });
  return exported;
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
