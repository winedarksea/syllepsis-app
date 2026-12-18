// Read-only look at a note without leaving the one in hand: a dialog on desktop, a bottom sheet on
// phones. "Open" and "Edit" go to the note through the editor, which adds the current note to the
// reading trail, so Back returns to it. Nothing here writes: the peek only reads the note.
// Opened on a search passage it scrolls to and marks that passage and its match, and "Open" lands
// there too. A
// table shows its header and first rows.

import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react';
import { api } from '../lib/api';
import { describeError, type DescribedError } from '../lib/describeError';
import type { RenderedFindText } from '../editor/renderedFindText';
import { PASSAGE_NO_LONGER_IN_NOTE_MESSAGE } from '../editor/usePassageLanding';
import type { SearchPassageLanding } from '../lib/searchPassageLanding';
import { arriveAtSearchPassage, type SearchPassageArrival } from '../lib/searchPassageRange';
import { useStore } from '../lib/store';
import { displayTitle, noteListTitle } from '../lib/utils';
import type { NoteDto, NoteScreenMode } from '../types';
import { DescribedErrorMessage } from './DescribedErrorMessage';
import { Dialog } from './Dialog';
import { MarkdownRenderer } from './MarkdownRenderer';
import { TableNotePreview } from './TableNotePreview';
import './NotePeek.css';

export interface NotePeekProps {
  noteId: string;
  /** Shown while the note loads (the card's title), so the heading does not jump. */
  fallbackTitle: string;
  onClose: () => void;
  /** Before "Open" or "Edit" leaves for the note: a host that is itself a dialog closes here. */
  onLeaveForNote?: () => void;
  /** Buttons for the host's own use of the peeked note (e.g. "Insert link"), before Close. Given
   * the loaded note (null while loading or failed), so an action can depend on it. */
  extraActions?: (loadedNote: NoteDto | null) => ReactNode;
  /** Why this note is shown, above its body (e.g. "Already in the book"). */
  contextLabel?: string;
  /** The search passage the peek was opened on; omitted or null shows the note from its top. Read
   * once, when the peek opens. */
  passageLanding?: SearchPassageLanding | null;
  /** The search that found the note: a table marks the rows holding all its words. */
  tableMatchQuery?: string;
}

type PeekLoad =
  | { status: 'loading' }
  | { status: 'loaded'; note: NoteDto }
  | { status: 'failed'; error: DescribedError };

/** Bodies the peek cannot show as prose; the note itself has the right surface for them. */
const NON_PROSE_BODY_NOTICE: Partial<Record<NoteDto['type'], string>> = {
  picture: 'This note is a picture. Open it to see the image.',
  drawing: 'This note is a drawing. Open it to see the sketch.',
};

const PIN_LOCKED_NOTICE = 'This note is PIN-locked. Open it to unlock and read it.';

/** The note's prose, scrolled to `passageLanding` with the passage and its match marked as Read
 * mode does. The peek is read-only and short-lived, so the mark stays while it is open. */
function PeekProse({ markdown, passageLanding }: { markdown: string; passageLanding: SearchPassageLanding | null }) {
  const [landed, setLanded] = useState<SearchPassageArrival | null>(null);
  const landingStartedRef = useRef(false);
  const landOnPassage = useCallback((rendered: RenderedFindText) => {
    // Once: marking the match renders again, and the reader may have scrolled on since.
    if (!passageLanding || landingStartedRef.current) return;
    landingStartedRef.current = true;
    void arriveAtSearchPassage(rendered, passageLanding).then(setLanded);
  }, [passageLanding]);
  const passageGone = landed !== null && !landed.findTarget && !landed.passageHighlight;
  return <>
    {passageGone && <p className="note-peek-notice" role="status">{PASSAGE_NO_LONGER_IN_NOTE_MESSAGE}</p>}
    <MarkdownRenderer
      markdown={markdown}
      className="note-peek-body prose"
      findPattern={landed?.findTarget?.pattern}
      findMatchIndex={landed?.findTarget?.matchIndex}
      passageHighlight={landed?.passageHighlight}
      onRenderedText={landOnPassage}
    />
  </>;
}

function PeekBody({ note, passageLanding, tableMatchQuery }: {
  note: NoteDto; passageLanding: SearchPassageLanding | null; tableMatchQuery: string;
}) {
  // First, so a locked table's cells are never read.
  if (note.pin_locked && !note.unlocked) return <p className="note-peek-notice">{PIN_LOCKED_NOTICE}</p>;
  if (note.type === 'table') {
    return <>
      {note.summary && <p className="note-peek-summary">{note.summary}</p>}
      <TableNotePreview noteId={note.id} matchQuery={tableMatchQuery} />
    </>;
  }
  const notice = NON_PROSE_BODY_NOTICE[note.type];
  if (notice) {
    return <>
      {note.summary && <p className="note-peek-summary">{note.summary}</p>}
      <p className="note-peek-notice">{notice}</p>
    </>;
  }
  if (!note.body.trim()) return <p className="note-peek-notice">This note is empty.</p>;
  return <PeekProse markdown={note.body} passageLanding={passageLanding} />;
}

export function NotePeek({
  noteId, fallbackTitle, onClose, onLeaveForNote, extraActions, contextLabel, passageLanding: requestedLanding = null, tableMatchQuery = '',
}: NotePeekProps) {
  // Taken at mount: hosts build the landing while rendering, so its identity is not stable.
  const [passageLanding] = useState(requestedLanding);
  const [load, setLoad] = useState<PeekLoad>({ status: 'loading' });

  useEffect(() => {
    let cancelled = false;
    setLoad({ status: 'loading' });
    api.getNote(noteId)
      .then((note) => { if (!cancelled) setLoad({ status: 'loaded', note }); })
      .catch((error) => { if (!cancelled) setLoad({ status: 'failed', error: describeError(error) }); });
    return () => { cancelled = true; };
  }, [noteId]);

  const openIn = (mode: NoteScreenMode) => {
    onClose();
    onLeaveForNote?.();
    useStore.getState().openEditor(noteId, mode, mode === 'read' && passageLanding ? { passageLanding } : undefined);
  };

  const title = load.status === 'loaded' ? noteListTitle(load.note) : displayTitle(fallbackTitle);

  return (
    <Dialog
      open
      onClose={onClose}
      title={title}
      size="lg"
      className="note-peek"
      sheet
      actions={<>
        {extraActions?.(load.status === 'loaded' ? load.note : null)}
        <button type="button" className="btn btn--ghost" onClick={onClose}>Close</button>
        <button type="button" className="btn" onClick={() => openIn('edit')}>Edit</button>
        <button type="button" className="btn btn--primary" onClick={() => openIn('read')}>Open</button>
      </>}
    >
      {contextLabel && <p className="note-peek-context">{contextLabel}</p>}
      {load.status === 'loading' && <p className="note-peek-notice" role="status">Loading…</p>}
      {load.status === 'failed' && <DescribedErrorMessage error={load.error} prefix="Could not load this note: " />}
      {load.status === 'loaded' && (
        <PeekBody note={load.note} passageLanding={passageLanding} tableMatchQuery={tableMatchQuery} />
      )}
    </Dialog>
  );
}
