// Where the note would land: note before / this note / note after, its chapter, who will follow it
// and whether Book View will show it. A polite live region announces each fresh preview.

import { useEffect, useRef } from 'react';
import { useVisualViewport } from '../lib/useVisualViewport';
import type { PlacementNoteRef, PlacementPreview } from '../types/placement';
import type { NeighbourEdge, NeighbourProse, NeighbourProseLookup } from './neighbourProse';
import { chapterPathLabel } from './placementDialogConfig';
import { HIDDEN_FROM_BOOK_VIEW_NOTICE, newlyFollowingSentence, placementNoteRefLabel } from './placementPreviewText';
import type { PreviewRequestState } from './usePlacementPreview';

interface PlacementPreviewStripProps {
  previewState: PreviewRequestState<PlacementPreview>;
  noteTitle: string;
  /** Adds the neighbours' touching sentences; omit where the book's text is not loaded. */
  neighbourProse?: NeighbourProseLookup;
  /** The placed note's own opening sentence, from the same source. */
  noteProse?: NeighbourProse | null;
}

/** `keepInViewWhenKeyboardOpens`: the strip is the decision being asked for, so when the keyboard
 * shrinks the dialog body it scrolls the strip back into the body's visible part. */
export function PlacementPreviewStrip({
  previewState, noteTitle, neighbourProse, noteProse, keepInViewWhenKeyboardOpens = false,
}: PlacementPreviewStripProps & {
  keepInViewWhenKeyboardOpens?: boolean;
}) {
  const stripRef = useRef<HTMLElement>(null);
  const { keyboardOpen } = useVisualViewport();
  useEffect(() => {
    if (keepInViewWhenKeyboardOpens && keyboardOpen) stripRef.current?.scrollIntoView?.({ block: 'nearest' });
  }, [keepInViewWhenKeyboardOpens, keyboardOpen]);
  return (
    <section ref={stripRef} className="placement-preview" aria-label="Preview">
      <div role="status" aria-live="polite" className="placement-preview__status">
        <PlacementPreviewBody
          previewState={previewState}
          noteTitle={noteTitle}
          neighbourProse={neighbourProse}
          noteProse={noteProse}
        />
      </div>
    </section>
  );
}

function PlacementPreviewBody({ previewState, noteTitle, neighbourProse, noteProse }: PlacementPreviewStripProps) {
  if (previewState.status === 'idle') return <p className="placement-hint">Choose where the note goes to see a preview.</p>;
  if (previewState.status === 'loading') return <p className="placement-hint">Previewing…</p>;
  if (previewState.status === 'failed') {
    return <p className="placement-error">Could not preview this placement: {previewState.message}</p>;
  }
  const { preview } = previewState;
  if (preview.refusal_reason) return <p className="placement-error">{preview.refusal_reason}</p>;
  const followingSentence = newlyFollowingSentence(preview.newly_following);
  const chapter = chapterPathLabel(preview.chapter_path);
  return <>
    <p className="placement-preview__chapter">{chapter ? `In ${chapter}` : 'Not under a heading'}</p>
    <ol className="placement-preview__sequence">
      <li className="placement-preview__neighbour">
        {preview.previous
          ? <PlacementNeighbour note={preview.previous} edge="last-sentence" neighbourProse={neighbourProse} />
          : 'Start of the book'}
      </li>
      <li className="placement-preview__this-note" aria-current="true">
        <span className="placement-preview__note-title">{noteTitle}</span>
        <PlacementProse prose={noteProse ?? null} />
      </li>
      <li className="placement-preview__neighbour">
        {preview.next
          ? <PlacementNeighbour note={preview.next} edge="first-sentence" neighbourProse={neighbourProse} />
          : 'End of the book'}
      </li>
    </ol>
    {followingSentence && <p className="placement-preview__following">{followingSentence}</p>}
    {!preview.shown_in_book_view && <p className="placement-notice">{HIDDEN_FROM_BOOK_VIEW_NOTICE}</p>}
  </>;
}

/** The neighbour's title, and the sentence the placed note would touch. */
function PlacementNeighbour({ note, edge, neighbourProse }: {
  note: PlacementNoteRef;
  edge: NeighbourEdge;
  neighbourProse?: NeighbourProseLookup;
}) {
  return <>
    <span className="placement-preview__neighbour-title">{placementNoteRefLabel(note)}</span>
    <PlacementProse prose={neighbourProse?.(note.id, edge) ?? null} />
  </>;
}

function PlacementProse({ prose }: { prose: NeighbourProse | null }) {
  if (!prose) return null;
  return prose.kind === 'sentence'
    ? <span className="placement-preview__prose">{prose.text}</span>
    : <span className="placement-preview__prose placement-preview__prose--none">{prose.label}</span>;
}
