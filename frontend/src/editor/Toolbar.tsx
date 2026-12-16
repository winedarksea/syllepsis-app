// Formatting toolbar for the Lexical body editor.
import { useCallback, useEffect, useRef, useState, type ReactNode, type MouseEvent } from 'react';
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
import { useAnchoredPopoverPosition } from '../lib/useAnchoredPopoverPosition';
import { useWorkspaceNoticeStore } from '../workspaceNoticeStore';
import { Icon } from '../components/Icon';
import { useBackLayer } from '../lib/backLayers';
import { $insertEmptyPipeTable } from './insertPipeTable';
import type { OverflowMenuItem } from '../components/OverflowMenu';
import { $insertChecklistItem } from './insertChecklistItem';
import { NEW_LINKED_NOTE_COMMAND, OPEN_NOTE_LOOKUP_COMMAND } from './noteLinkInsertion';
import { APP_SHORTCUTS, formatShortcutKeys } from '../lib/appShortcuts';
import { listenForOutsidePress } from '../lib/outsidePress';
import './Toolbar.css';

// Same keys as Search: with the caret in the body, ⌘K opens this lookup instead (NoteLinkWritingPlugin).
const NOTE_LINK_ACTION_LABEL = `Link to existing note (${formatShortcutKeys(APP_SHORTCUTS.openSearch)})`;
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

function MenuButton({ label, icon, children, onOpen }: {
  label: string; icon: string; children: ReactNode; onOpen: () => void;
}) {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const panelRef = useRef<HTMLDivElement>(null);
  const pointerActivation = useRef(false);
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
  useBackLayer(open, () => close(true));
  useEffect(() => {
    if (!open) return;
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
    document.addEventListener('keydown', onKeyDown);
    const stopListeningForOutsidePress = listenForOutsidePress(
      (target) => !rootRef.current?.contains(target) && !panelRef.current?.contains(target),
      () => close(false),
    );
    return () => {
      document.removeEventListener('keydown', onKeyDown);
      stopListeningForOutsidePress();
    };
  }, [open, close, moveFocusAfterTrigger]);
  const panelPosition = useAnchoredPopoverPosition(open, triggerRef, panelRef, { align: 'end' });
  return (
    <div className="editor-toolbar-menu" data-toolbar-menu={label.toLowerCase()} ref={rootRef}>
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

export function Toolbar({ compact = false, compactHost, newLinkedNoteDisabledReason = null, extractSelection }: {
  compact?: boolean;
  compactHost?: HTMLElement | null;
  /** Why a linked note cannot be started here, or null when it can. */
  newLinkedNoteDisabledReason?: string | null;
  /** The note's Extract selection action (useNoteStructureActions). */
  extractSelection?: OverflowMenuItem;
}) {
  const [textIsSelected, setTextIsSelected] = useState(false);
  const [editor] = useLexicalComposerContext();
  const latestWritingSelection = useRef<RangeSelection | null>(null);

  const rememberSelection = useCallback(() => {
    const rootElement = editor.getRootElement();
    if (rootElement && !rootElement.contains(rootElement.ownerDocument.activeElement)) return;
    const selectedRange = editor.getEditorState().read(() => $getSelection());
    if ($isRangeSelection(selectedRange)) latestWritingSelection.current = selectedRange.clone();
  }, [editor]);
  const prepareInsertMenu = useCallback(() => {
    rememberSelection();
    const savedRange = latestWritingSelection.current;
    setTextIsSelected(savedRange !== null && !savedRange.isCollapsed());
  }, [rememberSelection]);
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
  const action = (
    label: string, icon: string, callback: () => void, visibleLabel?: string, asynchronous = false, disabledReason: string | null = null,
  ) => (
    <button
      type="button"
      title={disabledReason ?? label}
      disabled={disabledReason !== null}
      aria-label={label}
      data-toolbar-action={icon}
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
    {/* Also here because a narrow compact bar drops its own Bullet list button. */}
    {action('Bullet list', 'format_list_bulleted', () => formatSelectedLinesAsList(false), 'Bullet list')}
    {action('Numbered list', 'format_list_numbered', () => formatSelectedLinesAsList(true), 'Numbered list')}
    {action('Remove list', 'format_clear', () => editor.dispatchCommand(REMOVE_LIST_COMMAND, undefined), 'Remove list')}
  </>;
  const openNoteLookup = () => { editor.dispatchCommand(OPEN_NOTE_LOOKUP_COMMAND, undefined); };
  const startLinkedNote = () => { editor.dispatchCommand(NEW_LINKED_NOTE_COMMAND, undefined); };
  const newLinkedNoteAction = (visibleLabel?: string) => action(
    'New linked note', 'add_link', startLinkedNote, visibleLabel, false, newLinkedNoteDisabledReason,
  );
  // Asynchronous: it opens a dialog, which the body must not take the focus back from.
  const extractSelectionAction = (visibleLabel?: string) => extractSelection && action(
    'Extract selection', 'output', extractSelection.onSelect, visibleLabel, true,
    extractSelection.disabled ? extractSelection.title ?? 'Not available for this note' : null,
  );
  const insertOptions = <>
    {action(NOTE_LINK_ACTION_LABEL, 'link', openNoteLookup, 'Link to existing note')}
    {newLinkedNoteAction('New linked note')}
    <p className="editor-toolbar-menu-hint">{newLinkedNoteDisabledReason ?? 'Start a separate thought and leave a link here.'}</p>
    {textIsSelected && extractSelectionAction('Extract selection…')}
    <span className="editor-format-divider" />
    {action('Insert table', 'table', $insertEmptyPipeTable, 'Table')}
    {action('Insert checklist', 'checklist', $insertChecklistItem, 'Checklist')}
    {action('Insert image', 'image', insertImage, 'Image', true)}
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
        <MenuButton label="Format" icon="format_size" onOpen={rememberSelection}>{formatOptions}</MenuButton>
        <MenuButton label="Insert" icon="add_circle_outline" onOpen={prepareInsertMenu}>{insertOptions}</MenuButton>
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
        {newLinkedNoteAction()}
        {extractSelectionAction()}
        <MenuButton label="Insert syntax token" icon="add_circle_outline" onOpen={rememberSelection}>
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
