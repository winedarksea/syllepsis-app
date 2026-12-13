// Owns one open note lookup while writing: the caret captured when it opened, the query (kept
// across a peek), and the three ways out: insert a link at that caret, peek and come back, or
// return to the caret untouched. Hosts open it through `openQuickLookup`; the ⌘K binding lives
// with each host (Edit and Source mode capture the caret differently).

import { useCallback, useEffect, useState, type ReactElement } from 'react';
import { NotePeek } from '../components/NotePeek';
import { showToast } from '../lib/toastStore';
import type { SearchHit } from '../types';
import { noteLinkText, noteTitleOrFirstLineLabel, type NoteLabelParts } from '../lib/noteLinkText';
import type { NoteLinkInsertionTarget } from './noteLinkInsertion';
import { InsertCitationButton } from './InsertCitationButton';
import { QuickLookupOverlay } from './QuickLookupOverlay';
import { useQuickLookupResults } from './useQuickLookupResults';

/** Said when the text around the captured caret changed while the lookup was open. */
export const CARET_GONE_NOTICE = 'The place you were writing changed, so no link was inserted. Put the caret back and try again.';

interface OpenLookup {
  insertionTarget: NoteLinkInsertionTarget | null;
}

interface PeekedHit {
  noteId: string;
  /** Label parts from the hit, for the link text (noteLinkText). */
  labelParts: NoteLabelParts;
}

function searchHitLabelParts(hit: SearchHit): NoteLabelParts {
  return { title: hit.title, firstLine: hit.first_line, summary: hit.summary };
}

export interface QuickLookupLauncher {
  /** Opens the lookup; `insertionTarget` null offers lookup and peek without inserting. */
  openQuickLookup: (insertionTarget: NoteLinkInsertionTarget | null) => void;
  /** The overlay or peek to render (null while closed). */
  quickLookupElement: ReactElement | null;
}

export function useQuickLookupLauncher(currentNoteId: string): QuickLookupLauncher {
  const [openLookup, setOpenLookup] = useState<OpenLookup | null>(null);
  const [query, setQuery] = useState('');
  const [highlightedIndex, setHighlightedIndex] = useState(0);
  const [peekedHit, setPeekedHit] = useState<PeekedHit | null>(null);
  const results = useQuickLookupResults(openLookup ? query : '', currentNoteId);

  const openQuickLookup = useCallback((insertionTarget: NoteLinkInsertionTarget | null) => {
    setOpenLookup({ insertionTarget });
    setQuery('');
    setHighlightedIndex(0);
    setPeekedHit(null);
  }, []);

  // What to do at the caret once the lookup has closed: run after the dialog's unmount, whose
  // focus restore puts the browser's caret in the body, and in the same commit as the closing key
  // or click, so no keystroke can land at that browser caret first.
  const [pendingCaretAction, setPendingCaretAction] = useState<{ run: () => void } | null>(null);
  useEffect(() => {
    if (!pendingCaretAction) return;
    setPendingCaretAction(null);
    pendingCaretAction.run();
  }, [pendingCaretAction]);

  const closeThen = (caretAction: (() => void) | null) => {
    setOpenLookup(null);
    setPeekedHit(null);
    if (caretAction) setPendingCaretAction({ run: caretAction });
  };

  const closeAndReturnToCaret = () => {
    const target = openLookup?.insertionTarget;
    closeThen(target ? () => target.restoreCaret() : null);
  };

  const insertLink = (noteId: string, linkText: string) => {
    const target = openLookup?.insertionTarget;
    if (!target) return;
    closeThen(() => {
      if (!target.insertNoteLink({ linkText, noteId })) showToast({ kind: 'error', message: CARET_GONE_NOTICE });
    });
  };

  const canInsertLink = openLookup?.insertionTarget != null;
  let quickLookupElement: ReactElement | null = null;
  if (openLookup && peekedHit) {
    quickLookupElement = (
      <NotePeek
        noteId={peekedHit.noteId}
        fallbackTitle={noteTitleOrFirstLineLabel(peekedHit.labelParts)}
        onClose={() => setPeekedHit(null)}
        extraActions={(loadedNote) => canInsertLink && (<>
          <InsertCitationButton
            loadedNote={loadedNote}
            onInsertCitation={(citationText) => insertLink(peekedHit.noteId, citationText)}
          />
          {/* Waits for the note: the loaded note says whether it is PIN-locked, which the link's
              text must not reveal. */}
          <button
            type="button"
            className="btn"
            disabled={!loadedNote}
            onClick={() => loadedNote && insertLink(
              peekedHit.noteId,
              noteLinkText({ ...peekedHit.labelParts, pinLocked: loadedNote.pin_locked }),
            )}
          >
            Insert link
          </button>
        </>)}
      />
    );
  } else if (openLookup) {
    quickLookupElement = (
      <QuickLookupOverlay
        query={query}
        onQueryChange={(nextQuery) => { setQuery(nextQuery); setHighlightedIndex(0); }}
        results={results}
        highlightedIndex={highlightedIndex}
        onHighlightedIndexChange={setHighlightedIndex}
        onPeek={(hit: SearchHit) => setPeekedHit({ noteId: hit.note_id, labelParts: searchHitLabelParts(hit) })}
        // The search index never holds a PIN-locked note, so a hit is never one to label neutrally.
        onInsertLink={(hit: SearchHit) => insertLink(hit.note_id, noteLinkText(searchHitLabelParts(hit)))}
        canInsertLink={canInsertLink}
        onClose={closeAndReturnToCaret}
      />
    );
  }
  return { openQuickLookup, quickLookupElement };
}
