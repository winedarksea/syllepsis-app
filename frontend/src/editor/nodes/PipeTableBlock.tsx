// The edit-mode view of a markdown pipe table: a grid editor by default, with the raw lines behind
// the Table menu's "Edit as Markdown". The node's markdown only changes on an edit, so an untouched table is saved
// as the exact bytes it was read from; a grid edit writes the normalized `serializePipeTable` form.
// A source that can't be written back with the same cells only ever opens as Source.

import { useLexicalComposerContext } from '@lexical/react/LexicalComposerContext';
import { useLexicalEditable } from '@lexical/react/useLexicalEditable';
import type { LexicalEditor, NodeKey } from 'lexical';
import { useCallback, useEffect, useRef, useState } from 'react';
import type { RefObject } from 'react';
import { TableGridEditor } from '../TableGridEditor';
import { parsePipeTable, serializePipeTable } from '../pipeTableMarkdown';
import type { PipeTable, PipeTableColumnAlignment } from '../pipeTableMarkdown';
import { applyColumnChange, gridColumnCount } from '../tableGridOperations';
import type { TableColumnChange } from '../tableGridOperations';
import './PipeTableBlock.css';

// Lexical listens on its root element, so keys typed here would otherwise also be handled as
// editor input. Stopped natively on the block's own elements; the grid and the textarea read
// their events with native listeners further in, which run before this stop.
const EVENTS_KEPT_FROM_THE_EDITOR = [
  'keydown', 'keyup', 'keypress', 'beforeinput', 'paste', 'cut', 'copy', 'drop', 'dragstart',
  'compositionstart', 'compositionupdate', 'compositionend',
];
const MINIMUM_SOURCE_TEXTAREA_ROWS = 2;
const NEW_COLUMN_ALIGNMENT: PipeTableColumnAlignment = 'none';

export type WritePipeTableMarkdown = (markdown: string) => void;
/** Supplied by the node module, which this file can't import back without a cycle. */
export type WritePipeTableMarkdownToNode = (editor: LexicalEditor, nodeKey: NodeKey, markdown: string) => void;

function useEventsKeptFromTheEditor(elementRef: RefObject<HTMLElement | null>) {
  useEffect(() => {
    const element = elementRef.current;
    if (!element) return;
    const keepFromEditor = (event: Event) => event.stopPropagation();
    for (const type of EVENTS_KEPT_FROM_THE_EDITOR) element.addEventListener(type, keepFromEditor);
    return () => {
      for (const type of EVENTS_KEPT_FROM_THE_EDITOR) element.removeEventListener(type, keepFromEditor);
    };
  }, [elementRef]);
}

function PipeTableSourceEditor({ markdown, writeMarkdown }: {
  markdown: string;
  writeMarkdown: WritePipeTableMarkdown;
}) {
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);

  useEffect(() => {
    const textarea = textareaRef.current;
    if (!textarea) return;
    // `input` is read natively, and kept from the editor here: the block doesn't stop it, since
    // the grid's React onChange is delegated from the React root through that same event.
    const commitTypedText = (event: Event) => {
      event.stopPropagation();
      writeMarkdown(textarea.value);
    };
    textarea.addEventListener('input', commitTypedText);
    return () => textarea.removeEventListener('input', commitTypedText);
  }, [writeMarkdown]);

  // Uncontrolled so a re-render after each committed keystroke never moves the caret; only an
  // outside change (undo) is written back.
  useEffect(() => {
    const textarea = textareaRef.current;
    if (textarea && textarea.value !== markdown) textarea.value = markdown;
  }, [markdown]);

  return (
    <textarea
      ref={textareaRef}
      className="pipe-table-source"
      defaultValue={markdown}
      rows={Math.max(MINIMUM_SOURCE_TEXTAREA_ROWS, markdown.split('\n').length)}
      spellCheck={false}
      aria-label="Markdown table"
    />
  );
}

/** Alignments resized to the grid: a paste can widen the table without a column change. */
function alignmentsForColumnCount(alignments: PipeTableColumnAlignment[], columnCount: number) {
  if (alignments.length >= columnCount) return alignments.slice(0, columnCount);
  return [...alignments, ...Array<PipeTableColumnAlignment>(columnCount - alignments.length).fill(NEW_COLUMN_ALIGNMENT)];
}

/** `lastDeletedColumnAlignment` fills a column put back by the grid's undo toast; the grid only
 *  keeps the latest delete's undo live, so it is always that column's alignment. */
function nextTableAfterGridEdit(
  previous: PipeTable,
  rows: string[][],
  columnChange: TableColumnChange | undefined,
  lastDeletedColumnAlignment: PipeTableColumnAlignment,
): PipeTable {
  const columnCountChanged = gridColumnCount(rows) !== gridColumnCount(previous.rows);
  const fill = columnChange?.kind === 'restore_deleted' ? lastDeletedColumnAlignment : NEW_COLUMN_ALIGNMENT;
  const alignments = columnChange && columnCountChanged
    ? applyColumnChange(previous.alignments, columnChange, fill)
    : previous.alignments;
  return { rows, alignments: alignmentsForColumnCount(alignments, gridColumnCount(rows)) };
}

interface GridState {
  /** The node markdown last passed in. */
  nodeMarkdown: string;
  /** Markdown the grid wrote that the node hasn't shown yet: Lexical commits updates later. */
  pendingWrites: string[];
  table: PipeTable | null;
}

function initialGridState(markdown: string): GridState {
  return { nodeMarkdown: markdown, pendingWrites: [], table: parsePipeTable(markdown) };
}

/** Follows a new node markdown. The grid's own writes arrive in order and keep the grid as
 *  edited (re-parsing a write that is behind the latest keystroke would undo that keystroke and
 *  move the caret); anything else (undo, the Source view) re-parses. */
function gridStateForNodeMarkdown(state: GridState, markdown: string): GridState {
  if (markdown === state.nodeMarkdown) return state;
  const writeIndex = state.pendingWrites.indexOf(markdown);
  if (writeIndex >= 0) {
    return { ...state, nodeMarkdown: markdown, pendingWrites: state.pendingWrites.slice(writeIndex + 1) };
  }
  return initialGridState(markdown);
}

export function PipeTableBlock({ nodeKey, markdown, writeMarkdownToNode }: {
  nodeKey: NodeKey;
  markdown: string;
  writeMarkdownToNode: WritePipeTableMarkdownToNode;
}) {
  const [editor] = useLexicalComposerContext();
  const writeMarkdown = useCallback(
    (nextMarkdown: string) => writeMarkdownToNode(editor, nodeKey, nextMarkdown),
    [editor, nodeKey, writeMarkdownToNode],
  );
  const isEditable = useLexicalEditable();
  const [storedGridState, setGridState] = useState<GridState>(() => initialGridState(markdown));
  const gridState = gridStateForNodeMarkdown(storedGridState, markdown);
  if (gridState !== storedGridState) setGridState(gridState);
  const { table } = gridState;
  const [sourceRequested, setSourceRequested] = useState(false);
  const showSource = sourceRequested || table === null;
  const [pasteError, setPasteError] = useState<string | null>(null);
  const blockRef = useRef<HTMLDivElement | null>(null);
  useEventsKeptFromTheEditor(blockRef);

  // Two edits in one tick (a paste then a keystroke) must build on each other, not on the render.
  const latestTableRef = useRef(table);
  useEffect(() => {
    latestTableRef.current = table;
  }, [table]);

  const lastDeletedColumnAlignmentRef = useRef<PipeTableColumnAlignment>(NEW_COLUMN_ALIGNMENT);
  const updateRows = useCallback((
    transform: (previousRows: string[][]) => string[][],
    columnChange?: TableColumnChange,
  ) => {
    const previous = latestTableRef.current;
    if (!previous) return;
    const next = nextTableAfterGridEdit(previous, transform(previous.rows), columnChange, lastDeletedColumnAlignmentRef.current);
    if (columnChange?.kind === 'delete' && next.alignments.length < previous.alignments.length) {
      lastDeletedColumnAlignmentRef.current = previous.alignments[columnChange.columnIndex] ?? NEW_COLUMN_ALIGNMENT;
    }
    const nextMarkdown = serializePipeTable(next);
    latestTableRef.current = next;
    setPasteError(null);
    setGridState((state) => ({ ...state, pendingWrites: [...state.pendingWrites, nextMarkdown], table: next }));
    writeMarkdown(nextMarkdown);
  }, [writeMarkdown]);

  return (
    <div className="pipe-table-block" contentEditable={false} ref={blockRef}>
      {showSource || table === null ? (
        <>
          <div className="pipe-table-toolbar">
            {table === null
              ? <span>This table can only be edited as Markdown.</span>
              : (
                <button type="button" className="btn btn--ghost btn--sm table-toolbar__button" onClick={() => setSourceRequested(false)}>
                  Show as grid
                </button>
              )}
          </div>
          <PipeTableSourceEditor markdown={markdown} writeMarkdown={writeMarkdown} />
        </>
      ) : (
        <TableGridEditor
          variant="inline"
          rows={table.rows}
          readOnly={!isEditable}
          updateRows={updateRows}
          onPasteError={setPasteError}
          extraTableMenuItems={[{ key: 'source', label: 'Edit as Markdown', onSelect: () => setSourceRequested(true) }]}
        />
      )}
      {pasteError && !showSource && <p className="pipe-table-error" role="alert">{pasteError}</p>}
    </div>
  );
}
