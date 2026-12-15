// Split the note before one of its headings, or (in Source mode) at the cursor, with a two-pane
// preview. Like MergeDialog, it stays open until the split succeeds and shows the error text when
// core refuses (locked note, failed save).

import { useEffect, useMemo, useRef, useState } from 'react';
import { Dialog } from '../components/Dialog';
import { useDiscardGuardedClose } from '../components/useDiscardGuardedClose';
import { describeError } from '../lib/describeError';
import type { HeadingSplitPoint } from '../types';
import { splitPreview } from './noteStructurePreview';
import { matchOutlineHeadingToSplitPoint, type OutlineHeadingRequest, type OutlineHeadingSplitMatch } from './outlineHeadingSplitPoint';
import { snapToCodePointBoundary, splitPointWithExpectedText, utf8ByteOffsetToUtf16Index, type SplitPointWithExpectedText } from './splitOffset';
import './NoteStructureDialogs.css';

const DISCARD_SPLIT_TITLE_MESSAGE = 'Discard the second note title you typed?';
const CURSOR_CHOICE = 'cursor';
const HEADING_CHOICE_PREFIX = 'heading:';
/** Heading levels below this are indented in the list, one step per level. */
const HEADING_INDENT_BASE_LEVEL = 1;

/** Resolves to an error message, or null once the split succeeded. `splitPoint` carries the UTF-8
 *  byte offset core expects and the previewed text around it, which core checks. */
export type SplitRunner = (splitPoint: SplitPointWithExpectedText, secondTitle?: string) => Promise<string | null>;

export function SplitDialog({
  body,
  sourceCursorIndex,
  requestedHeading = null,
  loadHeadingSplitPoints,
  onClose,
  onSplit,
}: {
  body: string;
  /** The Source textarea's cursor (UTF-16), offered as "Split at cursor"; null outside Source. */
  sourceCursorIndex: number | null;
  /** The outline heading to split before, preselected when the note can be split there. Must keep
   *  its identity between renders, or the writer's own choice is reset. */
  requestedHeading?: OutlineHeadingRequest | null;
  loadHeadingSplitPoints: (body: string) => Promise<HeadingSplitPoint[]>;
  onClose: () => void;
  onSplit: SplitRunner;
}) {
  const [headings, setHeadings] = useState<HeadingSplitPoint[] | null>(null);
  const [headingLoadError, setHeadingLoadError] = useState<string | null>(null);
  const cursorIndex = sourceCursorIndex === null ? null : snapToCodePointBoundary(body, sourceCursorIndex);
  const cursorPreview = cursorIndex === null ? null : splitPreview(body, cursorIndex);
  // A cursor at the very start or end would leave one note empty, so it is not offered.
  const cursorSplitsText = !!cursorPreview?.first && !!cursorPreview.second;
  const [choice, setChoice] = useState<string | null>(cursorSplitsText && !requestedHeading ? CURSOR_CHOICE : null);
  const [secondTitle, setSecondTitle] = useState('');
  const [splitting, setSplitting] = useState(false);
  const [splitError, setSplitError] = useState<string | null>(null);
  const headingListRef = useRef<HTMLDivElement>(null);
  /** Where `requestedHeading` is among the loaded split points; null when none was requested. */
  const [requestedMatch, setRequestedMatch] = useState<OutlineHeadingSplitMatch | null>(null);

  useEffect(() => {
    let cancelled = false;
    loadHeadingSplitPoints(body)
      .then((points) => {
        if (cancelled) return;
        const requested = requestedHeading && matchOutlineHeadingToSplitPoint(requestedHeading, body, points);
        setHeadings(points);
        setRequestedMatch(requested);
        // A requested heading that cannot be split at leaves nothing chosen: another heading
        // preselected in its place could be split at by mistake.
        const defaultPoint = requested
          ? (requested.kind === 'split-point' ? requested.splitPoint : undefined)
          : points.at(0);
        setChoice((current) => current ?? (defaultPoint ? HEADING_CHOICE_PREFIX + defaultPoint.byte_start : null));
      })
      .catch((error) => { if (!cancelled) setHeadingLoadError(describeError(error).summary); });
    return () => { cancelled = true; };
  }, [body, loadHeadingSplitPoints, requestedHeading]);

  // In a long note the requested heading can be far down the list, out of sight.
  useEffect(() => {
    const headingList = headingListRef.current;
    const requestedChoice = headingList?.querySelector('input:checked')?.closest('label');
    if (!headingList || !requestedChoice || requestedMatch?.kind !== 'split-point') return;
    headingList.scrollTop += requestedChoice.getBoundingClientRect().top - headingList.getBoundingClientRect().top;
  }, [requestedMatch]);

  const chosenHeading = useMemo(
    () => headings?.find((heading) => HEADING_CHOICE_PREFIX + heading.byte_start === choice) ?? null,
    [choice, headings],
  );
  const splitAt = choice === CURSOR_CHOICE
    ? cursorIndex
    : chosenHeading ? utf8ByteOffsetToUtf16Index(body, chosenHeading.byte_start) : null;
  const preview = splitAt === null ? null : splitPreview(body, splitAt);

  const closeUnlessEdited = useDiscardGuardedClose({
    hasUnsavedInput: secondTitle.trim() !== '',
    onClose,
    discardMessage: DISCARD_SPLIT_TITLE_MESSAGE,
  });

  const runSplit = async () => {
    if (splitAt === null) return;
    setSplitting(true);
    setSplitError(null);
    // A heading split names the second note after its heading unless the user typed a title.
    const title = secondTitle.trim() || chosenHeading?.text.trim() || undefined;
    const error = await onSplit(splitPointWithExpectedText(body, splitAt), title);
    setSplitting(false);
    if (error) setSplitError(error);
    else onClose();
  };

  const noSplitPoint = headings !== null && headings.length === 0 && !cursorSplitsText;

  return (
    <Dialog
      open
      onClose={closeUnlessEdited}
      // Mid-split the result (or its refusal) must be seen.
      dismissible={!splitting}
      title="Split note"
      size="lg"
      className="editor-split-dialog"
      actions={<>
        <button className="btn" onClick={closeUnlessEdited} disabled={splitting}>Cancel</button>
        <button
          className="btn btn--primary"
          disabled={!preview?.second || !preview.first || splitting}
          onClick={() => void runSplit()}
        >
          {splitting ? 'Splitting…' : 'Split note'}
        </button>
      </>}
    >
      <fieldset className="note-structure-choices">
        <legend>Where the second note starts</legend>
        {cursorSplitsText && (
          <label className="note-structure-choice">
            <input type="radio" name="split-point" checked={choice === CURSOR_CHOICE} onChange={() => setChoice(CURSOR_CHOICE)} />
            <span>Split at cursor</span>
          </label>
        )}
        {requestedMatch?.kind === 'starts-the-note' && (
          <p className="note-structure-hint" role="status">
            “{requestedMatch.headingText || 'Untitled heading'}” starts the note, so there is nothing before it to split off.
          </p>
        )}
        {requestedMatch?.kind === 'not-found' && (
          <p className="note-structure-hint" role="status">
            That heading could not be matched to the note’s current text. Choose where to split.
          </p>
        )}
        {headings === null && !headingLoadError && <p className="note-structure-hint">Finding headings…</p>}
        {headingLoadError && <p className="note-structure-hint" role="alert">Could not list the headings: {headingLoadError}</p>}
        {headings && headings.length > 0 && (
          <div ref={headingListRef} className="note-structure-heading-list" role="group" aria-label="Split before this heading">
            {headings.map((heading) => (
              <label
                key={heading.byte_start}
                className="note-structure-choice"
                style={{ paddingInlineStart: `calc(var(--sp-3) * ${heading.level - HEADING_INDENT_BASE_LEVEL})` }}
              >
                <input
                  type="radio"
                  name="split-point"
                  checked={choice === HEADING_CHOICE_PREFIX + heading.byte_start}
                  onChange={() => setChoice(HEADING_CHOICE_PREFIX + heading.byte_start)}
                />
                <span>Before “{heading.text || '(empty heading)'}”</span>
              </label>
            ))}
          </div>
        )}
        {noSplitPoint && requestedMatch?.kind !== 'starts-the-note' && (
          <p className="note-structure-hint">
            This note has no headings to split before. Add a heading where the second note should
            start, or switch to Source and put the cursor there.
          </p>
        )}
      </fieldset>
      <label className="editor-dialog-field">
        <span>Second note title</span>
        <input
          value={secondTitle}
          onChange={(event) => setSecondTitle(event.target.value)}
          placeholder={chosenHeading?.text || 'Optional'}
        />
      </label>
      {preview && (
        <div className="editor-split-preview">
          <div>
            <strong>First note</strong>
            <pre>{preview.first || '(empty)'}</pre>
          </div>
          <div>
            <strong>Second note</strong>
            <pre>{preview.second || '(empty)'}</pre>
          </div>
        </div>
      )}
      {splitError && <div className="editor-dialog-error" role="alert">{splitError}</div>}
    </Dialog>
  );
}
