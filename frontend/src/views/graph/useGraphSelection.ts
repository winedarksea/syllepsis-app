// The Graph's selection for the open book: held in state for rendering, mirrored to the per-book
// memory so it survives the view unmounting for the editor, and resolved against every fresh
// analysis result (see graphSelection.ts for why it is re-resolved rather than trusted).

import { useCallback, useMemo, useState } from 'react';
import type { GraphAnalysisResult, GraphCluster } from '../../types';
import type { GraphCanvasSelection } from '../GraphCanvas';
import {
  EMPTY_GRAPH_SELECTION, resolveGraphSelection, selectionForCluster, selectionForNode,
  type ResolvedGraphSelection, type StoredGraphSelection,
} from './graphSelection';
import { recallGraphSelection, rememberGraphSelection } from './graphViewMemory';

export interface GraphSelectionControls {
  selection: ResolvedGraphSelection;
  canvasSelection: GraphCanvasSelection;
  /** True when the view mounted with a remembered selection (it came Back from the editor). */
  selectionWasRestored: boolean;
  selectNode: (nodeId: string | null) => void;
  selectCluster: (cluster: GraphCluster) => void;
  clearSelection: () => void;
}

export function useGraphSelection(result: GraphAnalysisResult | null, bookPath: string | null): GraphSelectionControls {
  const [selectionState, setSelectionState] = useState(() => ({
    bookPath, stored: recallGraphSelection(bookPath),
  }));
  const [selectionWasRestored] = useState(() => selectionState.stored !== null);
  // A book switch while mounted: adopt that book's remembered selection (render-time reset, so
  // the previous book's ids are never resolved against the new book's result).
  if (selectionState.bookPath !== bookPath) {
    setSelectionState({ bookPath, stored: recallGraphSelection(bookPath) });
  }
  const stored = selectionState.bookPath === bookPath ? selectionState.stored : null;

  const store = useCallback((next: StoredGraphSelection | null) => {
    setSelectionState({ bookPath, stored: next });
    rememberGraphSelection(bookPath, next);
  }, [bookPath]);

  const selection = useMemo(
    () => (result ? resolveGraphSelection(result, stored) : EMPTY_GRAPH_SELECTION),
    [result, stored],
  );
  const canvasSelection = useMemo<GraphCanvasSelection>(() => ({
    nodeId: selection.node?.id ?? null,
    clusterId: selection.cluster?.id ?? null,
    clusterMemberIds: new Set(selection.clusterMembers.map((member) => member.id)),
  }), [selection]);

  const selectNode = useCallback((nodeId: string | null) => {
    if (!result) return;
    store(nodeId === null ? null : selectionForNode(result, nodeId));
  }, [result, store]);
  const selectCluster = useCallback((cluster: GraphCluster) => {
    if (result) store(selectionForCluster(result, cluster));
  }, [result, store]);
  const clearSelection = useCallback(() => store(null), [store]);

  return { selection, canvasSelection, selectionWasRestored, selectNode, selectCluster, clearSelection };
}
