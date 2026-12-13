// Edit-mode Find counts in the text LexicalFindPlugin selects matches in (the Lexical text
// nodes), never the markdown: a link's URL holding the pattern is not counted.

import { act, cleanup, render } from '@testing-library/react';
import { useEffect } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { LexicalComposer } from '@lexical/react/LexicalComposer';
import { useLexicalComposerContext } from '@lexical/react/LexicalComposerContext';
import { $createLinkNode, LinkNode } from '@lexical/link';
import { $createParagraphNode, $createTextNode, $getRoot, type LexicalEditor } from 'lexical';
import { LexicalFindPlugin } from './editorLexicalPlugins';

function $linkedParagraph() {
  const paragraph = $createParagraphNode();
  const link = $createLinkNode('https://example.com/angle');
  link.append($createTextNode('source'));
  paragraph.append($createTextNode('See '), link, $createTextNode('. Mounting angle.'));
  $getRoot().append(paragraph);
}

function CaptureEditor({ onEditor }: { onEditor: (editor: LexicalEditor) => void }) {
  const [editor] = useLexicalComposerContext();
  useEffect(() => onEditor(editor), [editor, onEditor]);
  return null;
}

function FindPluginHarness({ reportSearchText, onEditor }: {
  reportSearchText: ((text: string) => void) | null;
  onEditor: (editor: LexicalEditor) => void;
}) {
  return (
    <LexicalComposer initialConfig={{
      namespace: 'find-search-text-test', nodes: [LinkNode], onError: (error: Error) => { throw error; },
    }}>
      <CaptureEditor onEditor={onEditor} />
      <LexicalFindPlugin activeMatch={null} enabled={false} navigationRequest={0} reportSearchText={reportSearchText} />
    </LexicalComposer>
  );
}

async function update(editor: LexicalEditor, change: () => void) {
  await act(async () => { editor.update(change, { discrete: true }); });
}

afterEach(() => {
  cleanup();
});

describe('LexicalFindPlugin search text', () => {
  it('reports the shown text (no link URL) after each edit while Find is open', async () => {
    const reportSearchText = vi.fn();
    let editor: LexicalEditor | null = null;
    render(<FindPluginHarness reportSearchText={reportSearchText} onEditor={(captured) => { editor = captured; }} />);
    await update(editor!, $linkedParagraph);
    expect(reportSearchText).toHaveBeenLastCalledWith('See source. Mounting angle.');

    await update(editor!, () => { $getRoot().getAllTextNodes().at(-1)?.setTextContent('. Tilted.'); });
    expect(reportSearchText).toHaveBeenLastCalledWith('See source. Tilted.');
  });

  it('walks nothing while Find is closed, and reads the current text when it opens', async () => {
    const reportSearchText = vi.fn();
    let editor: LexicalEditor | null = null;
    const onEditor = (captured: LexicalEditor) => { editor = captured; };
    const view = render(<FindPluginHarness reportSearchText={null} onEditor={onEditor} />);
    await update(editor!, $linkedParagraph);

    view.rerender(<FindPluginHarness reportSearchText={reportSearchText} onEditor={onEditor} />);
    expect(reportSearchText).toHaveBeenCalledTimes(1);
    expect(reportSearchText).toHaveBeenLastCalledWith('See source. Mounting angle.');
  });
});
