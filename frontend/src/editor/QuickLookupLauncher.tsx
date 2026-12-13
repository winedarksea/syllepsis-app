// Owns one open note lookup while writing: the caret captured when it opened, the query (kept
// across a peek), and the three ways out: insert a link at that caret, peek and come back, or
// return to the caret untouched. Hosts open it through `openQuickLookup`; the ⌘K binding lives
// with each host (Edit and Source mode capture the caret differently).

import { useCallback, useEffect, useState, type ReactElement } from 'react';
import { NotePeek } from '../components/NotePeek';
import { showToast } from '../lib/toastStore';
import type { SearchHit } from '../types';
import { searchHitTitle } from '../views/search/searchHitTitle';
import type { NoteLinkInsertionTarget } from './noteLinkInsertion';
import { QuickLookupOverlay } from './QuickLookupOverlay';
import { useQuickLookupResults } from './useQuickLookupResults';

/** Said when the text around the captured caret changed while the lookup was open. */
export const CARET_GONE_NOTICE = 'The place you were writing changed, so no link was inserted. Put the caret back and try again.';

interface OpenLookup {
  insertionTarget: NoteLinkInsertionTarget | null;
}

interface PeekedHit {
  noteId: string;
  title: string;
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
        fallbackTitle={peekedHit.title}
        onClose={() => setPeekedHit(null)}
        extraActions={canInsertLink && (
          <button type="button" className="btn" onClick={() => insertLink(peekedHit.noteId, peekedHit.title)}>
            Insert link
          </button>
        )}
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
        onPeek={(hit: SearchHit) => setPeekedHit({ noteId: hit.note_id, title: searchHitTitle(hit) })}
        onInsertLink={(hit: SearchHit) => insertLink(hit.note_id, searchHitTitle(hit))}
        canInsertLink={canInsertLink}
        onClose={closeAndReturnToCaret}
      />
    );
  }
  return { openQuickLookup, quickLookupElement };
}
