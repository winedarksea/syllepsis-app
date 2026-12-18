// Owns one open note lookup while writing: the caret captured when it opened, the query and the
// chosen note or passage (both kept across a peek), and the three ways out: insert a link at that
// caret, peek and come back, or return to the caret untouched. With a draft target it also offers
// "Compare with draft" for a passage (CompareWithDraftDialog), applied at that caret after closing,
// as a link is. Hosts open it through
// `openQuickLookup`; the ⌘K binding lives with each host (Edit and Source mode capture the caret
// differently).

import { useCallback, useEffect, useMemo, useRef, useState, type ReactElement } from 'react';
import { NotePeek } from '../components/NotePeek';
import { noteTitleOrFirstLineLabel } from '../lib/noteLinkText';
import { searchPassageLanding } from '../lib/searchPassageLanding';
import { showToast } from '../lib/toastStore';
import { usePassageLinkTarget } from '../lib/usePassageLinkTarget';
import { applyDraftChange, type DraftChangeRequest } from './applyDraftChange';
import { CompareWithDraftDialog } from './CompareWithDraftDialog';
import type { DraftPassageTarget } from './draftPassageTarget';
import type { NoteLinkInsertionTarget, NoteLinkToInsert } from './noteLinkInsertion';
import { PeekInsertLinkButtons } from './PeekInsertLinkButtons';
import { linkToHit, searchHitLabelParts } from './quickLookupLinks';
import { quickLookupOptions, type QuickLookupOption } from './quickLookupOptions';
import { QuickLookupOverlay } from './QuickLookupOverlay';
import { useQuickLookupResults } from './useQuickLookupResults';

/** Said when the text around the captured caret changed while the lookup was open. */
export const CARET_GONE_NOTICE = 'The place you were writing changed, so no link was inserted. Put the caret back and try again.';

interface OpenLookup {
  insertionTarget: NoteLinkInsertionTarget | null;
  /** Null when the draft may not be rewritten here (read-only, PIN- or lifecycle-locked). */
  draftTarget: DraftPassageTarget | null;
}

export interface QuickLookupLauncher {
  /** Opens the lookup; `insertionTarget` null offers lookup and peek without inserting, and
   * `draftTarget` null leaves out "Compare with draft". */
  openQuickLookup: (insertionTarget: NoteLinkInsertionTarget | null, draftTarget?: DraftPassageTarget | null) => void;
  /** The overlay or peek to render (null while closed). */
  quickLookupElement: ReactElement | null;
}

export function useQuickLookupLauncher(currentNoteId: string): QuickLookupLauncher {
  const [openLookup, setOpenLookup] = useState<OpenLookup | null>(null);
  const [query, setQuery] = useState('');
  const [highlightedIndex, setHighlightedIndex] = useState(0);
  const [peekedOption, setPeekedOption] = useState<QuickLookupOption | null>(null);
  // Over the peek or the list it was opened from, which it returns to when closed.
  const [comparedOption, setComparedOption] = useState<QuickLookupOption | null>(null);
  const { results, searchByMeaning } = useQuickLookupResults(openLookup ? query : '', currentNoteId);
  const options = useMemo(() => (results.status === 'done' ? quickLookupOptions(results.hits) : []), [results]);

  // Checked as soon as a passage is highlighted, so the insert button names the link's real
  // destination before it is pressed.
  const highlightedOption: QuickLookupOption | null = options[highlightedIndex] ?? null;
  const { target: highlightedPassageTarget, isConfirmed, confirmTarget } = usePassageLinkTarget(
    highlightedOption?.hit.note_id ?? null, highlightedOption?.passage ?? null,
  );
  useEffect(() => { void confirmTarget(); }, [confirmTarget]);

  // Bumped whenever the writer moves on, so an insert still waiting for its check is dropped.
  const insertAttempt = useRef(0);

  const openQuickLookup = useCallback((
    insertionTarget: NoteLinkInsertionTarget | null, draftTarget: DraftPassageTarget | null = null,
  ) => {
    insertAttempt.current += 1;
    setOpenLookup({ insertionTarget, draftTarget });
    setQuery('');
    setHighlightedIndex(0);
    setPeekedOption(null);
    setComparedOption(null);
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
    insertAttempt.current += 1;
    setOpenLookup(null);
    setPeekedOption(null);
    setComparedOption(null);
    if (caretAction) setPendingCaretAction({ run: caretAction });
  };

  const closeAndReturnToCaret = () => {
    const target = openLookup?.insertionTarget;
    closeThen(target ? () => target.restoreCaret() : null);
  };

  const insertLink = (link: NoteLinkToInsert) => {
    const target = openLookup?.insertionTarget;
    if (!target) return;
    closeThen(() => {
      if (!target.insertNoteLink(link)) showToast({ kind: 'error', message: CARET_GONE_NOTICE });
    });
  };

  const insertLinkToHighlightedOption = async () => {
    if (!highlightedOption) return;
    const { hit, passage } = highlightedOption;
    if (!passage || isConfirmed) {
      insertLink(linkToHit(hit, highlightedPassageTarget));
      return;
    }
    insertAttempt.current += 1;
    const attempt = insertAttempt.current;
    const confirmedTarget = await confirmTarget();
    // A section that turned out not to be linkable is not swapped for a note link behind the
    // writer's back: the lookup stays open and its button now says "Insert note link".
    if (attempt !== insertAttempt.current || confirmedTarget?.kind !== 'section') return;
    insertLink(linkToHit(hit, confirmedTarget));
  };

  const applyToDraft = (request: DraftChangeRequest) => {
    const draftTarget = openLookup?.draftTarget;
    if (draftTarget) closeThen(() => applyDraftChange(draftTarget, request));
  };

  const canInsertLink = openLookup?.insertionTarget != null;
  const draftSnapshot = openLookup?.draftTarget?.snapshot ?? null;
  let quickLookupElement: ReactElement | null = null;
  if (openLookup && comparedOption?.passage && draftSnapshot) {
    quickLookupElement = (
      <CompareWithDraftDialog
        hit={comparedOption.hit}
        passage={comparedOption.passage}
        snapshot={draftSnapshot}
        onApply={applyToDraft}
        onClose={() => setComparedOption(null)}
      />
    );
  } else if (openLookup && peekedOption) {
    const { hit, passage } = peekedOption;
    quickLookupElement = (
      <NotePeek
        noteId={hit.note_id}
        fallbackTitle={noteTitleOrFirstLineLabel(searchHitLabelParts(hit))}
        passageLanding={passage ? searchPassageLanding(query, passage) : null}
        tableMatchQuery={query}
        onClose={() => setPeekedOption(null)}
        extraActions={(loadedNote) => <>
          {draftSnapshot && passage && loadedNote && !loadedNote.pin_locked && (
            <button type="button" className="btn" onClick={() => setComparedOption(peekedOption)}>Compare with draft…</button>
          )}
          {canInsertLink && <PeekInsertLinkButtons option={peekedOption} loadedNote={loadedNote} onInsertLink={insertLink} />}
        </>}
      />
    );
  } else if (openLookup) {
    quickLookupElement = (
      <QuickLookupOverlay
        query={query}
        onQueryChange={(nextQuery) => {
          insertAttempt.current += 1;
          setQuery(nextQuery);
          setHighlightedIndex(0);
        }}
        results={results}
        options={options}
        highlightedIndex={highlightedIndex}
        onHighlightedIndexChange={(index) => {
          insertAttempt.current += 1;
          setHighlightedIndex(index);
        }}
        highlightedPassageTarget={highlightedPassageTarget}
        onPeek={(option) => {
          insertAttempt.current += 1;
          setPeekedOption(option);
        }}
        onInsertLink={() => { void insertLinkToHighlightedOption(); }}
        canInsertLink={canInsertLink}
        canCompareWithDraft={draftSnapshot !== null}
        onCompareWithDraft={(option) => {
          insertAttempt.current += 1;
          setComparedOption(option);
        }}
        onSearchByMeaning={() => {
          setHighlightedIndex(0);
          searchByMeaning();
        }}
        onClose={closeAndReturnToCaret}
      />
    );
  }
  return { openQuickLookup, quickLookupElement };
}
