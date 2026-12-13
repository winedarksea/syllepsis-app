// The Graph's keyboard-reachable side of the map. With nothing selected it lists the clusters;
// with a cluster selected it lists the members with why each one belongs there, and the selected
// note gets Open and Peek. Everything the canvas does by pointer is reachable here by Tab and
// Enter, and opening a note is always an explicit button, never a side effect of selecting.

import { useEffect, useMemo, useRef, useState } from 'react';
import { NotePeek } from '../components/NotePeek';
import { useStore } from '../lib/store';
import type { GraphAnalysisNode, GraphAnalysisResult, GraphCluster } from '../types';
import { describeGraphMemberRelations, describeGroupRelations } from './graph/graphMemberReasons';
import {
  clustersWithMembers, graphNodeTitle, type ResolvedGraphSelection,
} from './graph/graphSelection';
import './GraphClusterPanel.css';

interface GraphClusterPanelProps {
  result: GraphAnalysisResult;
  selection: ResolvedGraphSelection;
  onSelectCluster: (cluster: GraphCluster) => void;
  onSelectNode: (nodeId: string) => void;
  onClearSelection: () => void;
  onOpenNote: (nodeId: string) => void;
  /** "Name this cluster…": the host shows the dialog, so it outlives the refresh that follows
   * (naming renames the cluster, and the panel re-renders from the new analysis). */
  onNameCluster: (cluster: GraphCluster, members: readonly GraphAnalysisNode[]) => void;
  /** Move focus to the selection once it resolves: set when the view came back from the editor
   * with a remembered selection, so keyboard users land where they left. */
  focusRestoredSelection: boolean;
}

function notesPhrase(count: number): string {
  return count === 1 ? '1 note' : `${count} notes`;
}

/** Why a note sits outside every cluster, for the selected-outlier header. */
function unclusteredNoteStatus(node: GraphAnalysisNode): string {
  if (node.no_semantic_signal) return 'No meaning signal yet, so it is in no cluster';
  if (node.outlier) return 'An outlier: not close enough to any cluster';
  return 'In no cluster';
}

interface SelectedNoteActionsProps {
  node: GraphAnalysisNode;
  onOpen: () => void;
  onPeek: () => void;
}

function SelectedNoteActions({ node, onOpen, onPeek }: SelectedNoteActionsProps) {
  const title = graphNodeTitle(node);
  return (
    <div className="list-row__action-strip gv-panel-actions">
      <button type="button" className="btn btn--sm btn--primary" aria-label={`Open “${title}”`} onClick={onOpen}>Open</button>
      <button type="button" className="btn btn--sm btn--ghost" aria-label={`Peek at “${title}”`} onClick={onPeek}>Peek</button>
    </div>
  );
}

export function GraphClusterPanel({
  result, selection, onSelectCluster, onSelectNode, onClearSelection, onOpenNote, onNameCluster,
  focusRestoredSelection,
}: GraphClusterPanelProps) {
  const [peekedNode, setPeekedNode] = useState<GraphAnalysisNode | null>(null);
  const selectedRowButtonRef = useRef<HTMLButtonElement>(null);
  const firstMemberButtonRef = useRef<HTMLButtonElement>(null);
  const restoredFocusApplied = useRef(false);
  const panelRef = useRef<HTMLElement>(null);
  // Choosing a cluster or going back to the list replaces the button that had focus; without
  // this, focus would fall to the page and a keyboard user would start over from the top.
  const focusAfterRender = useRef<{ kind: 'first-member' } | { kind: 'cluster-row'; clusterId: number } | null>(null);
  const { node, cluster, clusterMembers } = selection;

  const declaredCategories = useStore((state) => state.categories);
  const hiddenCategoryNames = useMemo(
    () => new Set(declaredCategories.filter((category) => category.hidden_in_lists).map((category) => category.name)),
    [declaredCategories],
  );

  const clusters = useMemo(() => clustersWithMembers(result), [result]);
  const memberRelations = useMemo(
    () => describeGroupRelations(clusterMembers, result, hiddenCategoryNames),
    [clusterMembers, result, hiddenCategoryNames],
  );
  const unclusteredRelations = useMemo(
    () => (node && !cluster ? describeGraphMemberRelations(node, result.nodes, result, hiddenCategoryNames) : null),
    [node, cluster, result, hiddenCategoryNames],
  );

  // A canvas click can select a member far down the list: bring its row into view.
  useEffect(() => {
    selectedRowButtonRef.current?.scrollIntoView?.({ block: 'nearest' });
  }, [node?.id]);

  useEffect(() => {
    if (!focusRestoredSelection || restoredFocusApplied.current) return;
    if (!node && !cluster) return;
    restoredFocusApplied.current = true;
    (selectedRowButtonRef.current ?? firstMemberButtonRef.current)?.focus({ preventScroll: false });
  }, [focusRestoredSelection, node, cluster]);

  useEffect(() => {
    const pending = focusAfterRender.current;
    if (!pending) return;
    focusAfterRender.current = null;
    if (pending.kind === 'first-member') {
      firstMemberButtonRef.current?.focus();
    } else {
      panelRef.current?.querySelector<HTMLButtonElement>(`[data-cluster-id="${pending.clusterId}"]`)?.focus();
    }
  });

  const chooseCluster = (chosen: GraphCluster) => {
    focusAfterRender.current = { kind: 'first-member' };
    onSelectCluster(chosen);
  };
  const backToClusterList = () => {
    focusAfterRender.current = cluster ? { kind: 'cluster-row', clusterId: cluster.id } : null;
    onClearSelection();
  };

  const peek = peekedNode && (
    <NotePeek noteId={peekedNode.id} fallbackTitle={graphNodeTitle(peekedNode)} onClose={() => setPeekedNode(null)} />
  );

  if (!cluster && !node) {
    return (
      <aside ref={panelRef} className="gv-cluster-panel" aria-label="Graph selection">
        <header className="gv-panel-header">
          <h3 className="gv-panel-title">Clusters</h3>
          <p className="gv-panel-hint">Select a cluster or a note on the map to see why its notes belong together.</p>
        </header>
        {clusters.length === 0 ? (
          <p className="gv-panel-hint">This layout has no clusters yet. Select a note on the map.</p>
        ) : (
          <ul className="gv-panel-list" aria-label="Clusters">
            {clusters.map((candidate) => (
              <li key={candidate.id} className="list-row">
                <button
                  type="button"
                  className="list-row__body"
                  data-cluster-id={candidate.id}
                  onClick={() => chooseCluster(candidate)}
                >
                  <span className="list-row__title">{candidate.label}</span>
                  <span className="list-row__meta-line"><span>{notesPhrase(candidate.node_count)}</span></span>
                </button>
              </li>
            ))}
          </ul>
        )}
        {peek}
      </aside>
    );
  }

  if (!cluster && node) {
    return (
      <aside ref={panelRef} className="gv-cluster-panel" aria-label="Graph selection">
        <header className="gv-panel-header">
          <button type="button" className="btn btn--ghost btn--sm gv-panel-back" onClick={backToClusterList}>‹ All clusters</button>
          <h3 className="gv-panel-title">{graphNodeTitle(node)}</h3>
          <p className="gv-panel-hint">{unclusteredNoteStatus(node)}</p>
        </header>
        <ul className="gv-panel-list" aria-label="Selected note">
          <li className="list-row gv-member-row is-selected">
            <button ref={selectedRowButtonRef} type="button" className="list-row__body" aria-pressed onClick={() => onSelectNode(node.id)}>
              <span className="list-row__title">{graphNodeTitle(node)}</span>
              <span className="list-row__preview gv-member-reasons">{unclusteredRelations?.reasons.join(' · ')}</span>
            </button>
            <SelectedNoteActions node={node} onOpen={() => onOpenNote(node.id)} onPeek={() => setPeekedNode(node)} />
          </li>
        </ul>
        {peek}
      </aside>
    );
  }

  const selectedCluster = cluster!;
  return (
    <aside ref={panelRef} className="gv-cluster-panel" aria-label="Graph selection">
      <header className="gv-panel-header">
        <button type="button" className="btn btn--ghost btn--sm gv-panel-back" onClick={backToClusterList}>‹ All clusters</button>
        <h3 className="gv-panel-title">{selectedCluster.label}</h3>
        <div className="gv-panel-header-line">
          <span className="gv-panel-hint">{notesPhrase(clusterMembers.length)}</span>
          <button type="button" className="btn btn--sm" onClick={() => onNameCluster(selectedCluster, clusterMembers)}>Name this cluster…</button>
        </div>
      </header>
      <ul className="gv-panel-list" aria-label={`Notes in ${selectedCluster.label}`}>
        {clusterMembers.map((member, index) => {
          const selected = member.id === node?.id;
          return (
            <li key={member.id} className={`list-row gv-member-row${selected ? ' is-selected' : ''}`}>
              <button
                ref={selected ? selectedRowButtonRef : index === 0 ? firstMemberButtonRef : undefined}
                type="button"
                className="list-row__body"
                aria-pressed={selected}
                onClick={() => onSelectNode(member.id)}
              >
                <span className="list-row__title">{graphNodeTitle(member)}</span>
                <span className="list-row__preview gv-member-reasons">{memberRelations.get(member.id)?.reasons.join(' · ')}</span>
              </button>
              {selected && (
                <SelectedNoteActions node={member} onOpen={() => onOpenNote(member.id)} onPeek={() => setPeekedNode(member)} />
              )}
            </li>
          );
        })}
      </ul>
      {peek}
    </aside>
  );
}
