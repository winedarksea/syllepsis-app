// Merge-into-this-note picker. The dialog stays open while the merge runs and shows the error
// text when core refuses (lifecycle- or PIN-locked notes, failed save), so a refusal is never
// mistaken for success. Every selected note stays visible as a removable chip whatever the
// search filter or row limit, so nothing is merged (and trashed) without being seen.

import { useMemo, useState } from 'react';
import { Icon } from '../components/Icon';
import { isMergeableNote } from './lockedDraft';
import type { NoteDto } from '../types';

const MERGE_CANDIDATE_LIMIT = 40;
const MERGE_CHIP_LABEL_MAX_CHARS = 60;

/** Resolves to an error message, or null once the merge succeeded. */
export type MergeRunner = (sourceIds: string[]) => Promise<string | null>;

export function MergeDialog({
  target,
  allNotes,
  onClose,
  onMerge,
}: {
  target: NoteDto;
  allNotes: NoteDto[];
  onClose: () => void;
  onMerge: MergeRunner;
}) {
  const [query, setQuery] = useState('');
  const [selected, setSelected] = useState<string[]>([]);
  const [merging, setMerging] = useState(false);
  const [mergeError, setMergeError] = useState<string | null>(null);
  const candidates = useMemo(() => {
    const normalizedQuery = query.trim().toLowerCase();
    return allNotes
      .filter((note) => note.id !== target.id)
      .filter(isMergeableNote)
      .filter((note) => !normalizedQuery
        || note.id.toLowerCase().includes(normalizedQuery)
        || note.title.toLowerCase().includes(normalizedQuery)
        || note.summary.toLowerCase().includes(normalizedQuery))
      .slice(0, MERGE_CANDIDATE_LIMIT);
  }, [allNotes, query, target.id]);

  const notesById = useMemo(() => new Map(allNotes.map((note) => [note.id, note])), [allNotes]);

  const toggle = (id: string) => {
    setSelected((current) => current.includes(id)
      ? current.filter((candidate) => candidate !== id)
      : [...current, id]);
  };

  const runMerge = async () => {
    setMerging(true);
    setMergeError(null);
    const error = await onMerge(selected);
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
            {candidates.map((note) => (
              <label key={note.id} className="editor-merge-row">
                <input
                  type="checkbox"
                  checked={selected.includes(note.id)}
                  onChange={() => toggle(note.id)}
                />
                <span className="editor-merge-copy">
                  <strong>{note.title || note.id}</strong>
                  <small>{note.summary || note.body.slice(0, 120)}</small>
                </span>
              </label>
            ))}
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
            {merging ? 'Merging…' : `Merge ${selected.length || ''}`}
          </button>
        </div>
      </div>
    </div>
  );
}

/** Chip label: the title, else the first non-blank body line (untitled notes are common), else
 * the id when the note is no longer in the list. */
function mergeSourceLabel(note: NoteDto | undefined, id: string): string {
  if (!note) return id;
  if (note.title) return note.title;
  const firstLine = note.body.split('\n').find((line) => line.trim())?.trim();
  return firstLine ? firstLine.slice(0, MERGE_CHIP_LABEL_MAX_CHARS) : id;
}
