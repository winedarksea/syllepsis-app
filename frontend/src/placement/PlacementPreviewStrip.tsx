// Where the note would land: note before / this note / note after, its chapter, who will follow it
// and whether Book View will show it. A polite live region announces each fresh preview.

import { useEffect, useRef } from 'react';
import { useVisualViewport } from '../lib/useVisualViewport';
import type { PlacementPreview } from '../types/placement';
import { chapterPathLabel } from './placementDialogConfig';
import { HIDDEN_FROM_BOOK_VIEW_NOTICE, newlyFollowingSentence, placementNoteRefLabel } from './placementPreviewText';
import type { PreviewRequestState } from './usePlacementPreview';

interface PlacementPreviewStripProps {
  previewState: PreviewRequestState<PlacementPreview>;
  noteTitle: string;
}

/** `keepInViewWhenKeyboardOpens`: the strip is the decision being asked for, so when the keyboard
 * shrinks the dialog body it scrolls the strip back into the body's visible part. */
export function PlacementPreviewStrip({ previewState, noteTitle, keepInViewWhenKeyboardOpens = false }: PlacementPreviewStripProps & {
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
        <PlacementPreviewBody previewState={previewState} noteTitle={noteTitle} />
      </div>
    </section>
  );
}

function PlacementPreviewBody({ previewState, noteTitle }: PlacementPreviewStripProps) {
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
        {preview.previous ? placementNoteRefLabel(preview.previous) : 'Start of the book'}
      </li>
      <li className="placement-preview__this-note" aria-current="true">{noteTitle}</li>
      <li className="placement-preview__neighbour">
        {preview.next ? placementNoteRefLabel(preview.next) : 'End of the book'}
      </li>
    </ol>
    {followingSentence && <p className="placement-preview__following">{followingSentence}</p>}
    {!preview.shown_in_book_view && <p className="placement-notice">{HIDDEN_FROM_BOOK_VIEW_NOTICE}</p>}
  </>;
}
