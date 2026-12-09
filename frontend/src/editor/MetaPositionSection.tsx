// Position accordion section of MetaPanel: unsorted / under a category / after a note.
// "After note" placement goes through the server's insert_note_after (it also moves the anchor's
// former successors to follow this note), so the editor's unsaved text is saved first and the
// placed `prior` is applied to the editor's current note (onPersistedPlacement). Category
// placement and the join kind stay ordinary field edits saved with the note.

import { useEffect, useMemo, useState } from 'react';
import { humanize, displayTitle } from '../lib/utils';
import { placementApi } from '../lib/placementApi';
import { anchorLabel } from '../lib/placementLabels';
import { descendantNoteIds } from '../lib/noteDescendants';
import { expectOwnNoteUpdate } from '../lib/ownNoteUpdates';
import { SectionHead } from './MetaPanelParts';
import { PRIOR_KINDS } from './metaPanelOptions';
import type { Category, NoteDto, NoteTitleEntry, PriorKind, PriorRef } from '../types';
import type { PlacementSuggestions } from '../types/placement';
import type { PersistedPlacement } from './persistedPlacement';

type PriorMode = 'none' | 'category' | 'note';

/** Option values in the Suggested group carry this prefix, so a pick there (and only there) asks
 * the server to re-check that the suggested anchor is still visible. */
const SUGGESTED_OPTION_PREFIX = 'suggested:';

interface MetaPositionSectionProps {
  note: NoteDto;
  categories: Category[];
  otherNotes: NoteTitleEntry[];
  isOpen: boolean;
  onToggle: () => void;
  patch: (partial: Partial<NoteDto>) => void;
  onPersistedPlacement: (placement: PersistedPlacement) => void;
  /** Saves the editor's unsaved text; resolves false (and nothing is placed) if that fails. */
  saveBeforePlacement: () => Promise<boolean>;
}

export function MetaPositionSection({
  note, categories, otherNotes, isOpen, onToggle, patch, onPersistedPlacement, saveBeforePlacement,
}: MetaPositionSectionProps) {
  const [suggestions, setSuggestions] = useState<PlacementSuggestions | null>(null);
  // "After note" picked but no target yet: the note stays unplaced until one is chosen.
  const [choosingNoteTarget, setChoosingNoteTarget] = useState(false);
  const [placing, setPlacing] = useState(false);
  const [placementError, setPlacementError] = useState<string | null>(null);
  const [placementWarnings, setPlacementWarnings] = useState<string[]>([]);

  // A locked note is outside the search corpus, so it never has suggestions.
  const wantsSuggestions = isOpen && !note.pin_locked;
  useEffect(() => {
    if (!wantsSuggestions) return;
    let superseded = false;
    placementApi.placementSuggestions([note.id])
      .then((all) => { if (!superseded) setSuggestions(all[0] ?? null); })
      .catch(() => { if (!superseded) setSuggestions(null); });
    return () => { superseded = true; };
  }, [wantsSuggestions, note.id]);

  const anchors = suggestions?.anchors ?? [];
  const sortedOtherNotes = useMemo(() => {
    const descendants = descendantNoteIds(note.id, otherNotes);
    return otherNotes
      .filter((n) => !descendants.has(n.id))
      .map((n) => ({ id: n.id, label: displayTitle(n.title, n.summary, n.body_first_line) }))
      .sort((a, b) => a.label.localeCompare(b.label));
  }, [note.id, otherNotes]);

  const storedMode: PriorMode =
    !note.prior ? 'none' : 'category' in note.prior.target ? 'category' : 'note';
  const priorMode: PriorMode = choosingNoteTarget && storedMode === 'none' ? 'note' : storedMode;
  const noteTargetId = note.prior && 'note' in note.prior.target ? note.prior.target.note : '';

  const placeAfter = async (afterId: string, anchorFromSuggestion: boolean) => {
    if (!afterId || afterId === noteTargetId) return;
    setPlacementError(null);
    setPlacementWarnings([]);
    setPlacing(true);
    try {
      if (!(await saveBeforePlacement())) return;
      const kind: PriorKind = note.prior?.kind ?? 'new_paragraph';
      const releaseExpectation = expectOwnNoteUpdate(note.id);
      let result;
      try {
        result = await placementApi.insertNoteAfter(note.id, afterId, kind, anchorFromSuggestion);
      } catch (e) {
        releaseExpectation();
        throw e;
      }
      // Only the placement is taken from the server copy. The editor applies it to its current
      // note: `note` here predates the save above, and its body would be a stale save baseline.
      onPersistedPlacement({ prior: result.note.prior, updated: result.note.metadata.dates.updated });
      setPlacementWarnings(result.warnings);
      setChoosingNoteTarget(false);
    } catch (e) {
      setPlacementError(String(e));
    } finally {
      setPlacing(false);
    }
  };

  const setPriorMode = (mode: PriorMode) => {
    setPlacementError(null);
    if (mode === 'note') {
      // Default to the best suggestion, never an arbitrary first note; with none, stay unplaced.
      if (anchors.length > 0) {
        void placeAfter(anchors[0].note_id, true);
      } else {
        setChoosingNoteTarget(true);
      }
      return;
    }
    setChoosingNoteTarget(false);
    if (mode === 'none') return patch({ prior: undefined });
    const kind: PriorKind = note.prior?.kind ?? 'new_paragraph';
    const target: PriorRef = { category: categories[0]?.name ?? '' };
    patch({ prior: { target, kind } });
  };
  const setPriorKind = (kind: PriorKind) => {
    if (!note.prior) return;
    patch({ prior: { ...note.prior, kind } });
  };

  return (
    <section className="meta-section">
      <SectionHead icon="sort" label="Position" isOpen={isOpen} onToggle={onToggle} />
      {isOpen && (
        <div className="dp-section-body">
          <div className="meta-row">
            <select
              aria-label="Position"
              value={priorMode}
              disabled={placing}
              onChange={(e) => setPriorMode(e.target.value as PriorMode)}
            >
              <option value="none">Unsorted</option>
              <option value="category">Under category</option>
              <option value="note">After note</option>
            </select>
            {priorMode === 'category' && note.prior && 'category' in note.prior.target && (
              <select
                aria-label="Category"
                value={note.prior.target.category}
                onChange={(e) => patch({ prior: { ...note.prior!, target: { category: e.target.value } } })}
              >
                {categories.length === 0 && <option value="">(no categories)</option>}
                {categories.map((c) => <option key={c.name} value={c.name}>{c.long_name || c.name}</option>)}
              </select>
            )}
            {priorMode === 'note' && (
              <select
                aria-label="After note"
                value={noteTargetId}
                disabled={placing}
                onChange={(e) => {
                  const picked = e.target.value;
                  void (picked.startsWith(SUGGESTED_OPTION_PREFIX)
                    ? placeAfter(picked.slice(SUGGESTED_OPTION_PREFIX.length), true)
                    : placeAfter(picked, false));
                }}
              >
                {!noteTargetId && <option value="">Not placed: choose a note</option>}
                {anchors.length > 0 && (
                  <optgroup label="Suggested">
                    {anchors.map((a) => (
                      <option key={`suggested-${a.note_id}`} value={`${SUGGESTED_OPTION_PREFIX}${a.note_id}`}>{anchorLabel(a)}</option>
                    ))}
                  </optgroup>
                )}
                <optgroup label="All notes">
                  {sortedOtherNotes.map((n) => <option key={n.id} value={n.id}>{n.label}</option>)}
                </optgroup>
              </select>
            )}
            {storedMode !== 'none' && note.prior && (
              <select
                aria-label="Join"
                value={note.prior.kind}
                onChange={(e) => setPriorKind(e.target.value as PriorKind)}
              >
                {PRIOR_KINDS.map((k) => <option key={k} value={k}>{humanize(k)}</option>)}
              </select>
            )}
          </div>
          {placementError && <div className="dp-lock-error" role="alert">{placementError}</div>}
          {placementWarnings.map((warning) => (
            <p key={warning} className="meta-hint" role="status">{warning}</p>
          ))}
        </div>
      )}
    </section>
  );
}
