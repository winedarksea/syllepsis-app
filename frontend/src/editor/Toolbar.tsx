// Formatting toolbar for the Lexical body editor.
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode, type MouseEvent } from 'react';
import { createPortal } from 'react-dom';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { useLexicalComposerContext } from '@lexical/react/LexicalComposerContext';
import {
  $createRangeSelectionFromDom, $getNodeByKey, $getRoot, $getSelection, $setSelection, $isRangeSelection, $isTextNode, $isElementNode,
  $createParagraphNode, FORMAT_TEXT_COMMAND, type RangeSelection,
} from 'lexical';
import { $setBlocksType } from '@lexical/selection';
import { $createHeadingNode, $createQuoteNode } from '@lexical/rich-text';
import {
  INSERT_UNORDERED_LIST_COMMAND, INSERT_ORDERED_LIST_COMMAND, REMOVE_LIST_COMMAND,
} from '@lexical/list';
import { api } from '../lib/api';
import { useStore } from '../lib/store';
import { useWorkspaceNoticeStore } from '../workspaceNoticeStore';
import { Icon } from '../components/Icon';
import type { RegisterMenuDismissal } from './useNoteBackNavigation';
import { $insertEmptyPipeTable } from './insertPipeTable';
import { OPEN_NOTE_LOOKUP_COMMAND } from './noteLinkInsertion';
import { APP_SHORTCUTS, formatShortcutKeys } from '../lib/appShortcuts';
import './Toolbar.css';

// Same keys as Search: with the caret in the body, ⌘K opens this lookup instead (NoteLinkWritingPlugin).
const NOTE_LINK_ACTION_LABEL = `Link to a note (${formatShortcutKeys(APP_SHORTCUTS.openSearch)})`;
const IMAGE_FILTER = [{ name: 'Images', extensions: ['png', 'jpg', 'jpeg', 'gif', 'webp', 'svg'] }];
const SYNTAX_SNIPPETS: { label: string; description: string; text: string }[] = [
  { label: 'Cloze', description: 'Cloze deletion for flashcards', text: '||text||' },
  { label: 'due:', description: 'Task due date', text: 'due:' },
  { label: 'start:', description: 'Task start date', text: 'start:' },
  { label: 'done:', description: 'Task completion date', text: 'done:' },
  { label: 'waiting:', description: 'Waiting on another task', text: 'waiting:' },
  { label: 'blocked-by:', description: 'Blocked by another task', text: 'blocked-by:' },
  { label: 'loc:', description: 'Location pin', text: 'loc:' },
  { label: '%%comment%%', description: 'Hidden comment (stripped from exports)', text: '%%comment%%' },
  { label: '#tag', description: 'Inline category tag', text: '#' },
];

function setSelectionIfValid(selection: RangeSelection): boolean {
  const anchorNode = $getNodeByKey(selection.anchor.key);
  const focusNode = $getNodeByKey(selection.focus.key);
  const getPointLimit = (point: RangeSelection['anchor'], node: typeof anchorNode) => {
    if (!node) return null;
    if (point.type === 'text' && $isTextNode(node)) return node.getTextContentSize();
    if (point.type === 'element' && $isElementNode(node)) return node.getChildrenSize();
    return null;
  };
  const anchorLimit = getPointLimit(selection.anchor, anchorNode);
  const focusLimit = getPointLimit(selection.focus, focusNode);
  if (anchorLimit === null || focusLimit === null || selection.anchor.offset < 0 || selection.focus.offset < 0 || selection.anchor.offset > anchorLimit || selection.focus.offset > focusLimit) return false;
  $setSelection(selection.clone());
  return true;
}

function MenuButton({ label, icon, children, onOpen, registerMenuDismissal }: {
  label: string; icon: string; children: ReactNode; onOpen: () => void;
  registerMenuDismissal?: RegisterMenuDismissal;
}) {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const panelRef = useRef<HTMLDivElement>(null);
  const pointerActivation = useRef(false);
  const [panelPosition, setPanelPosition] = useState<CSSProperties>({ visibility: 'hidden' });
  const menuId = `toolbar-menu-${label.toLowerCase()}`;
  const close = useCallback((restoreFocus: boolean) => {
    setOpen(false);
    if (restoreFocus) requestAnimationFrame(() => triggerRef.current?.focus());
  }, []);
  const toggle = () => {
    if (!open) {
      onOpen();
      if (!pointerActivation.current) requestAnimationFrame(() => panelRef.current?.querySelector<HTMLButtonElement>('button')?.focus());
    }
    pointerActivation.current = false;
    setOpen(!open);
  };
  const moveFocusAfterTrigger = useCallback(() => {
    const focusableElements = Array.from(document.querySelectorAll<HTMLElement>(
      'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [contenteditable="true"], [tabindex]:not([tabindex="-1"])',
    )).filter((element) => !panelRef.current?.contains(element));
    const triggerIndex = focusableElements.indexOf(triggerRef.current!);
    close(false);
    focusableElements[triggerIndex + 1]?.focus();
  }, [close]);
  useEffect(() => {
    if (!open) return;
    const unregisterMenuDismissal = registerMenuDismissal?.(() => close(true));
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && !event.defaultPrevented) { event.preventDefault(); close(true); }
      if (event.key === 'Tab' && panelRef.current?.contains(document.activeElement)) {
        const menuButtons = Array.from(panelRef.current.querySelectorAll<HTMLButtonElement>('button:not([disabled])'));
        const activeIndex = menuButtons.indexOf(document.activeElement as HTMLButtonElement);
        if (event.shiftKey && activeIndex === 0) {
          event.preventDefault();
          close(false);
          triggerRef.current?.focus();
        } else if (!event.shiftKey && activeIndex === menuButtons.length - 1) {
          event.preventDefault();
          moveFocusAfterTrigger();
        }
      }
    };
    const onPointerDown = (event: PointerEvent) => {
      if (event.target instanceof Node && !rootRef.current?.contains(event.target) && !panelRef.current?.contains(event.target)) close(false);
    };
    document.addEventListener('keydown', onKeyDown);
    document.addEventListener('pointerdown', onPointerDown);
    return () => {
      unregisterMenuDismissal?.();
      document.removeEventListener('keydown', onKeyDown);
      document.removeEventListener('pointerdown', onPointerDown);
    };
  }, [open, close, moveFocusAfterTrigger, registerMenuDismissal]);
  useLayoutEffect(() => {
    if (!open) return;
    const positionPanel = () => {
      const anchor = triggerRef.current?.getBoundingClientRect();
      const panel = panelRef.current;
      if (!anchor || !panel) return;
      const viewportWidth = document.documentElement.clientWidth;
      const viewportHeight = window.visualViewport?.height ?? window.innerHeight;
      const viewportOffsetTop = window.visualViewport?.offsetTop ?? 0;
      const gap = 8;
      const panelWidth = panel.offsetWidth;
      const panelHeight = panel.scrollHeight;
      const left = Math.max(gap, Math.min(anchor.right - panelWidth, viewportWidth - panelWidth - gap));
      const below = viewportOffsetTop + viewportHeight - anchor.bottom - gap;
      const above = anchor.top - viewportOffsetTop - gap;
      const placeAbove = below < Math.min(panelHeight, 220) && above > below;
      const maxHeight = Math.max(80, placeAbove ? above : below);
      const top = placeAbove ? Math.max(viewportOffsetTop + gap, anchor.top - Math.min(panelHeight, maxHeight) - gap) : anchor.bottom + gap;
      setPanelPosition({ left, top, maxHeight, visibility: 'visible' });
    };
    positionPanel();
    window.addEventListener('resize', positionPanel);
    window.addEventListener('scroll', positionPanel, true);
    window.visualViewport?.addEventListener('resize', positionPanel);
    window.visualViewport?.addEventListener('scroll', positionPanel);
    return () => {
      window.removeEventListener('resize', positionPanel);
      window.removeEventListener('scroll', positionPanel, true);
      window.visualViewport?.removeEventListener('resize', positionPanel);
      window.visualViewport?.removeEventListener('scroll', positionPanel);
    };
  }, [open]);
  return (
    <div className="editor-toolbar-menu" ref={rootRef}>
      <button
        ref={triggerRef}
        type="button"
        title={label}
        aria-label={label}
        aria-expanded={open}
        aria-controls={menuId}
        className={open ? 'active' : ''}
        onMouseDown={(event) => { pointerActivation.current = true; event.preventDefault(); }}
        onClick={toggle}
      >
        <Icon name={icon} size={18} /><span className="editor-toolbar-menu-label">{label}</span>
      </button>
      {open && createPortal(<div ref={panelRef} style={panelPosition} className="editor-toolbar-menu-panel" id={menuId} role="group" aria-label={`${label} options`} onClick={(event) => {
        if ((event.target as HTMLElement).closest('button')) close(false);
      }}>{children}</div>, document.body)}
    </div>
  );
}

export function Toolbar({ compact = false, compactHost, registerMenuDismissal }: {
  compact?: boolean;
  compactHost?: HTMLElement | null;
  registerMenuDismissal?: RegisterMenuDismissal;
}) {
  const [editor] = useLexicalComposerContext();
  const latestWritingSelection = useRef<RangeSelection | null>(null);

  const rememberSelection = useCallback(() => {
    const rootElement = editor.getRootElement();
    if (rootElement && !rootElement.contains(rootElement.ownerDocument.activeElement)) return;
    const selectedRange = editor.getEditorState().read(() => $getSelection());
    if ($isRangeSelection(selectedRange)) latestWritingSelection.current = selectedRange.clone();
  }, [editor]);
  // Lexical can clear its committed selection by the time a keyboard user reaches the toolbar.
  useEffect(() => editor.registerUpdateListener(rememberSelection), [editor, rememberSelection]);

  const handleToolbarFocus = () => {
    const rootElement = editor.getRootElement();
    const domSelection = rootElement?.ownerDocument.getSelection();
    if (!domSelection || !rootElement?.contains(domSelection.anchorNode) || !rootElement.contains(domSelection.focusNode)) return;
    const range = editor.getEditorState().read(() => {
      const lexicalRange = $getSelection();
      const browserRange = $createRangeSelectionFromDom(domSelection, editor);
      if ($isRangeSelection(lexicalRange) && (!browserRange || (
        lexicalRange.anchor.is(browserRange.anchor) && lexicalRange.focus.is(browserRange.focus)
      ))) return lexicalRange;
      return browserRange;
    }, { editor });
    if (range) latestWritingSelection.current = range.clone();
    // An outstanding selectionchange can refocus Lexical and send the next toolbar keystroke to the note.
    domSelection.removeAllRanges();
  };

  const restoreToolbarAction = useCallback((callback: () => void) => {
    rememberSelection();
    const savedRange = latestWritingSelection.current;
    editor.update(() => {
      if (savedRange) setSelectionIfValid(savedRange);
      callback();
    });
    editor.focus();
  }, [editor, rememberSelection]);

  const insertImage = useCallback(async () => {
    rememberSelection();
    const imageBookmark = latestWritingSelection.current;
    try {
      const selected = await openDialog({ multiple: false, title: 'Insert image', filters: IMAGE_FILTER });
      if (!selected || typeof selected !== 'string') return;
      const rel = await api.importAsset(selected);
      editor.update(() => {
        if (imageBookmark) setSelectionIfValid(imageBookmark);
        if (!$isRangeSelection($getSelection())) $getRoot().selectEnd();
        const selection = $getSelection();
        if ($isRangeSelection(selection)) selection.insertText(`![image](${rel})`);
      });
    } catch (error) {
      const bookPath = useStore.getState().book?.path;
      if (bookPath) useWorkspaceNoticeStore.getState().showWorkspaceNotice(bookPath, `Could not insert the image: ${String(error)}`);
    } finally {
      editor.focus();
    }
  }, [editor, rememberSelection]);

  const formatText = useCallback((format: 'bold' | 'italic' | 'strikethrough' | 'code' | 'underline') => {
    editor.dispatchCommand(FORMAT_TEXT_COMMAND, format);
  }, [editor]);
  const setBlock = useCallback((to: 'paragraph' | 'h2' | 'h3' | 'quote') => {
    const selection = $getSelection();
    if (!$isRangeSelection(selection)) return;
    $setBlocksType(selection, () => {
      if (to === 'h2') return $createHeadingNode('h2');
      if (to === 'h3') return $createHeadingNode('h3');
      if (to === 'quote') return $createQuoteNode();
      return $createParagraphNode();
    });
  }, []);
  const insertSnippet = useCallback((text: string) => {
    const selection = $getSelection();
    if ($isRangeSelection(selection)) selection.insertText(text);
  }, []);
  const formatSelectedLinesAsList = useCallback((ordered: boolean) => {
    const selection = $getSelection();
    const text = $isRangeSelection(selection) ? selection.getTextContent() : '';
    if ($isRangeSelection(selection) && text.includes('\n')) {
      selection.insertText(text.split(/\r?\n/).map((line, index) => {
        const trimmed = line.trim();
        return trimmed ? (ordered ? `${index + 1}. ${trimmed}` : `- ${trimmed}`) : '';
      }).join('\n'));
      return;
    }
    editor.dispatchCommand(ordered ? INSERT_ORDERED_LIST_COMMAND : INSERT_UNORDERED_LIST_COMMAND, undefined);
  }, [editor]);
  const keepSelection = (event: MouseEvent) => {
    // A blur can temporarily clear Lexical's active selection after keyboard focus enters the menu.
    rememberSelection();
    event.preventDefault();
  };
  const action = (label: string, icon: string, callback: () => void, visibleLabel?: string, asynchronous = false) => (
    <button
      type="button"
      title={label}
      aria-label={label}
      onMouseDown={keepSelection}
      onClick={() => asynchronous ? void callback() : restoreToolbarAction(callback)}
    >
      <Icon name={icon} size={18} />
      {visibleLabel && <span>{visibleLabel}</span>}
    </button>
  );
  const formatOptions = <>
    {action('Underline', 'format_underlined', () => formatText('underline'), 'Underline')}
    {action('Strikethrough', 'strikethrough_s', () => formatText('strikethrough'), 'Strikethrough')}
    {action('Inline code', 'code', () => formatText('code'), 'Inline code')}
    <span className="editor-format-divider" />
    {action('Normal text', 'notes', () => setBlock('paragraph'), 'Normal text')}
    {action('Heading 2', 'format_h2', () => setBlock('h2'), 'Heading 2')}
    {action('Heading 3', 'format_h3', () => setBlock('h3'), 'Heading 3')}
    {action('Block quote', 'format_quote', () => setBlock('quote'), 'Block quote')}
    <span className="editor-format-divider" />
    {action('Numbered list', 'format_list_numbered', () => formatSelectedLinesAsList(true), 'Numbered list')}
    {action('Remove list', 'format_clear', () => editor.dispatchCommand(REMOVE_LIST_COMMAND, undefined), 'Remove list')}
  </>;
  const openNoteLookup = () => { editor.dispatchCommand(OPEN_NOTE_LOOKUP_COMMAND, undefined); };
  const insertOptions = <>
    {action('Insert image', 'image', insertImage, 'Insert image', true)}
    {action('Insert table', 'table', $insertEmptyPipeTable, 'Insert table')}
    {action(NOTE_LINK_ACTION_LABEL, 'link', openNoteLookup, 'Link to a note')}
    <span className="editor-format-divider" />
    {SYNTAX_SNIPPETS.map((snippet) => (
      <button key={snippet.label} type="button" className="editor-syntax-item" title={snippet.description} onMouseDown={keepSelection} onClick={() => restoreToolbarAction(() => insertSnippet(snippet.text))}>
        <code className="editor-syntax-item-code">{snippet.label}</code>
        <span className="editor-syntax-item-desc">{snippet.description}</span>
      </button>
    ))}
  </>;

  const toolbar = (
    <div className={`editor-format-toolbar${compact ? ' is-compact' : ''}`} role="group" aria-label="Formatting" onFocusCapture={handleToolbarFocus}>
      {compact ? <>
        {action('Bold (⌘B)', 'format_bold', () => formatText('bold'))}
        {action('Italic (⌘I)', 'format_italic', () => formatText('italic'))}
        {action('Bullet list', 'format_list_bulleted', () => formatSelectedLinesAsList(false))}
        <MenuButton label="Format" icon="format_size" onOpen={rememberSelection} registerMenuDismissal={registerMenuDismissal}>{formatOptions}</MenuButton>
        <MenuButton label="Insert" icon="add_circle_outline" onOpen={rememberSelection} registerMenuDismissal={registerMenuDismissal}>{insertOptions}</MenuButton>
      </> : <>
        {action('Bold (⌘B)', 'format_bold', () => formatText('bold'))}
        {action('Italic (⌘I)', 'format_italic', () => formatText('italic'))}
        {action('Underline', 'format_underlined', () => formatText('underline'))}
        {action('Strikethrough', 'strikethrough_s', () => formatText('strikethrough'))}
        {action('Inline code', 'code', () => formatText('code'))}
        <span className="editor-format-divider" />{action('Normal text', 'notes', () => setBlock('paragraph'))}
        {action('Heading 2', 'format_h2', () => setBlock('h2'))}{action('Heading 3', 'format_h3', () => setBlock('h3'))}
        {action('Block quote', 'format_quote', () => setBlock('quote'))}
        <span className="editor-format-divider" />{action('Bullet list', 'format_list_bulleted', () => formatSelectedLinesAsList(false))}
        {action('Numbered list', 'format_list_numbered', () => formatSelectedLinesAsList(true))}
        {action('Remove list', 'format_clear', () => editor.dispatchCommand(REMOVE_LIST_COMMAND, undefined))}
        <span className="editor-format-divider" />
        {action('Insert image', 'image', insertImage, undefined, true)}
        {action('Insert table', 'table', $insertEmptyPipeTable)}
        {action(NOTE_LINK_ACTION_LABEL, 'link', openNoteLookup)}
        <MenuButton label="Insert syntax token" icon="add_circle_outline" onOpen={rememberSelection} registerMenuDismissal={registerMenuDismissal}>
          {SYNTAX_SNIPPETS.map((snippet) => (
            <button key={snippet.label} type="button" className="editor-syntax-item" title={snippet.description} onMouseDown={keepSelection} onClick={() => restoreToolbarAction(() => insertSnippet(snippet.text))}>
              <code className="editor-syntax-item-code">{snippet.label}</code>
              <span className="editor-syntax-item-desc">{snippet.description}</span>
            </button>
          ))}
        </MenuButton>
      </>}
    </div>
  );
  return compact && compactHost ? createPortal(toolbar, compactHost) : toolbar;
}
