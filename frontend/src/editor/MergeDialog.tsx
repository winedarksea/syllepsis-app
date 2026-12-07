// Merge source picker: chooses the notes to merge into the current one, then hands them to the
// editable preview (views/duplicates/MergePreviewDialog), which is where the merge is committed.
// Candidates are ranked by passage overlap, then similarity, then label (mergeCandidateRanking).
// The dialog stays open and shows the error when the hand-off fails (e.g. the unsaved-text save
// failed). Every selected note stays visible as a removable chip whatever the search filter or
// row limit, so nothing is merged (and trashed) without being seen.

import { useEffect, useMemo, useState } from 'react';
import { Icon } from '../components/Icon';
import { api } from '../lib/api';
import { isMergeableNote } from './lockedDraft';
import {
  EMPTY_MERGE_RANKING_SIGNALS,
  mergeCandidateReasonText,
  mergeNoteLabel,
  mergeRankingSignalsFrom,
  noteMatchesMergeQuery,
  rankMergeCandidates,
  type MergeRankingSignals,
} from './mergeCandidateRanking';
import type { NoteDto } from '../types';

const MERGE_CANDIDATE_LIMIT = 40;
const MERGE_CHIP_LABEL_MAX_CHARS = 60;

/** Resolves to an error message, or null once the selection was handed to the preview. */
export type MergeSourcesHandler = (sourceIds: string[]) => Promise<string | null>;

/** Overlap and similarity for `targetId`. Either may be unavailable (no embeddings yet, index
 * busy); the picker then ranks by what it has, and every note is still listed and searchable. */
function useMergeRankingSignals(targetId: string): MergeRankingSignals {
  const [signals, setSignals] = useState<MergeRankingSignals>(EMPTY_MERGE_RANKING_SIGNALS);
  useEffect(() => {
    let cancelled = false;
    void Promise.allSettled([
      Promise.resolve().then(() => api.overlapCandidates(targetId)),
      Promise.resolve().then(() => api.relatedNotes(targetId)),
    ]).then(([overlap, related]) => {
      if (cancelled) return;
      setSignals(mergeRankingSignalsFrom(
        overlap.status === 'fulfilled' ? overlap.value : [],
        related.status === 'fulfilled' ? related.value : [],
      ));
    });
    return () => { cancelled = true; };
  }, [targetId]);
  return signals;
}

export function MergeDialog({
  target,
  allNotes,
  onClose,
  onContinue,
}: {
  target: NoteDto;
  allNotes: NoteDto[];
  onClose: () => void;
  onContinue: MergeSourcesHandler;
}) {
  const [query, setQuery] = useState('');
  const [selected, setSelected] = useState<string[]>([]);
  const [merging, setMerging] = useState(false);
  const [mergeError, setMergeError] = useState<string | null>(null);
  const rankingSignals = useMergeRankingSignals(target.id);
  const candidates = useMemo(() => {
    const normalizedQuery = query.trim().toLowerCase();
    const matching = allNotes
      .filter((note) => note.id !== target.id)
      .filter(isMergeableNote)
      .filter((note) => noteMatchesMergeQuery(note, normalizedQuery));
    return rankMergeCandidates(matching, rankingSignals).slice(0, MERGE_CANDIDATE_LIMIT);
  }, [allNotes, query, rankingSignals, target.id]);

  const notesById = useMemo(() => new Map(allNotes.map((note) => [note.id, note])), [allNotes]);

  const toggle = (id: string) => {
    setSelected((current) => current.includes(id)
      ? current.filter((candidate) => candidate !== id)
      : [...current, id]);
  };

  const runMerge = async () => {
    setMerging(true);
    setMergeError(null);
    const error = await onContinue(selected);
    setMerging(false);
    if (error) setMergeError(error);
    else onClose();
  };

  return (
    <div className="editor-dialog-backdrop" role="presentation" onClick={merging ? undefined : onClose}>
      <div className="editor-dialog" role="dialog" aria-modal="true" onClick={(event) => event.stopPropagation()}>
        <div className="editor-dialog-header">
          <h3>Merge into current note</h3>
          <button onClick={onClose} aria-label="Close" disabled={merging}><Icon name="close" size={16} /></button>
        </div>
        <div className="editor-dialog-body">
          <div className="editor-dialog-target">
            Target: <strong>{target.title || target.id}</strong>
          </div>
          {selected.length > 0 && (
            <div className="meta-chips editor-merge-selected" aria-label="Notes selected to merge">
              {selected.map((id) => {
                const label = mergeSourceLabel(notesById.get(id), id);
                return (
                  <span key={id} className="meta-chip">
                    {label}
                    <button
                      type="button"
                      className="meta-chip-x"
                      onClick={() => toggle(id)}
                      disabled={merging}
                      aria-label={`Remove ${label} from merge`}
                    >
                      ×
                    </button>
                  </span>
                );
              })}
            </div>
          )}
          <input
            className="editor-dialog-search"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="Search notes to merge..."
            autoFocus
          />
          <div className="editor-merge-list">
            {candidates.map(({ note, label, reason }) => {
              const reasonText = mergeCandidateReasonText(reason);
              return (
                <label key={note.id} className="editor-merge-row">
                  <input
                    type="checkbox"
                    checked={selected.includes(note.id)}
                    onChange={() => toggle(note.id)}
                  />
                  <span className="editor-merge-copy">
                    <strong>{label}</strong>
                    <small>{note.summary || note.body.slice(0, 120)}</small>
                  </span>
                  {reasonText && <span className="editor-merge-reason">{reasonText}</span>}
                </label>
              );
            })}
          </div>
          {mergeError && <div className="editor-dialog-error" role="alert">{mergeError}</div>}
        </div>
        <div className="editor-dialog-actions">
          <button className="picker-btn picker-btn-secondary" onClick={onClose} disabled={merging}>Cancel</button>
          <button
            className="picker-btn picker-btn-primary"
            disabled={selected.length === 0 || merging}
            onClick={() => void runMerge()}
          >
            {merging ? 'Preparing…' : `Preview merge${selected.length ? ` of ${selected.length}` : ''}`}
          </button>
        </div>
      </div>
    </div>
  );
}

/** Chip label: the row label, or the id when the note is no longer in the list. */
function mergeSourceLabel(note: NoteDto | undefined, id: string): string {
  return note ? mergeNoteLabel(note).slice(0, MERGE_CHIP_LABEL_MAX_CHARS) : id;
}
