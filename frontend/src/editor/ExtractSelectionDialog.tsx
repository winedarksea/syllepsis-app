// Move the selected text to a new note and leave a link where it was. Previews both notes. A
// Source selection has exact offsets; an Edit/Read selection is located by its text, and when that
// text occurs more than once the user picks the occurrence (never a guess).

import { useMemo, useState } from 'react';
import { Dialog } from '../components/Dialog';
import { useDiscardGuardedClose } from '../components/useDiscardGuardedClose';
import { extractFallbackTitle, extractPreview, occurrenceContext, suggestedTitleFromText } from './noteStructurePreview';
import { locateSelectedTextInBody, type BodyTextRange } from './selectedTextLocation';
import { utf16IndexToUtf8ByteOffset } from './splitOffset';
import './NoteStructureDialogs.css';

const DISCARD_EXTRACT_TITLE_MESSAGE = 'Discard the title you typed for the new note?';
/** Characters shown on each side of an occurrence when the user picks among repeats. */
const OCCURRENCE_CONTEXT_CHARS = 40;

/** Where the text to extract came from: Source gives offsets, Edit and Read give only the text. */
export type ExtractSelection =
  | { kind: 'source_range'; range: BodyTextRange }
  | { kind: 'rendered_text'; text: string };

export interface ExtractRequestFromDialog {
  rangeStartUtf8Byte: number;
  rangeEndUtf8Byte: number;
  /** The exact body text at that range; core refuses if the saved body differs. */
  expectedText: string;
  newTitle: string;
}

/** Resolves to an error message, or null once the extract succeeded. */
export type ExtractRunner = (request: ExtractRequestFromDialog) => Promise<string | null>;

function candidateRanges(body: string, selection: ExtractSelection): BodyTextRange[] {
  return selection.kind === 'source_range' ? [selection.range] : locateSelectedTextInBody(body, selection.text);
}

export function ExtractSelectionDialog({
  body,
  selection,
  sourceTitle,
  onClose,
  onExtract,
}: {
  body: string;
  selection: ExtractSelection;
  /** The open note's title: core names the new note after it when no title is typed. */
  sourceTitle: string;
  onClose: () => void;
  onExtract: ExtractRunner;
}) {
  const candidates = useMemo(() => candidateRanges(body, selection), [body, selection]);
  const [chosenIndex, setChosenIndex] = useState<number | null>(candidates.length === 1 ? 0 : null);
  const chosenRange = chosenIndex === null ? null : candidates[chosenIndex] ?? null;
  const preview = chosenRange ? extractPreview(body, chosenRange) : null;
  const suggestedTitle = suggestedTitleFromText(preview?.movedText ?? (selection.kind === 'rendered_text' ? selection.text : ''));
  const [typedTitle, setTypedTitle] = useState<string | null>(null);
  const title = typedTitle ?? suggestedTitle;
  const [extracting, setExtracting] = useState(false);
  const [extractError, setExtractError] = useState<string | null>(null);

  const closeUnlessEdited = useDiscardGuardedClose({
    hasUnsavedInput: typedTitle !== null && typedTitle.trim() !== '' && typedTitle !== suggestedTitle,
    onClose,
    discardMessage: DISCARD_EXTRACT_TITLE_MESSAGE,
  });

  const runExtract = async () => {
    if (!chosenRange || !preview?.movedText) return;
    setExtracting(true);
    setExtractError(null);
    const error = await onExtract({
      rangeStartUtf8Byte: utf16IndexToUtf8ByteOffset(body, chosenRange.start),
      rangeEndUtf8Byte: utf16IndexToUtf8ByteOffset(body, chosenRange.end),
      expectedText: body.slice(chosenRange.start, chosenRange.end),
      newTitle: title.trim(),
    });
    setExtracting(false);
    if (error) setExtractError(error);
    else onClose();
  };

  const linkLabel = title.trim() || extractFallbackTitle(sourceTitle);

  return (
    <Dialog
      open
      onClose={closeUnlessEdited}
      dismissible={!extracting}
      title="Extract to linked note"
      size="lg"
      className="editor-extract-dialog"
      actions={<>
        <button className="btn" onClick={closeUnlessEdited} disabled={extracting}>Cancel</button>
        <button
          className="btn btn--primary"
          disabled={!preview?.movedText || extracting}
          onClick={() => void runExtract()}
        >
          {extracting ? 'Extracting…' : 'Extract'}
        </button>
      </>}
    >
      {candidates.length === 0 && (
        <p className="note-structure-hint" role="alert">
          The selected text could not be found in the note exactly as written (formatting such as
          bold or links changes it). Switch to Source, select the text there, and try again.
        </p>
      )}
      {candidates.length > 1 && (
        <fieldset className="note-structure-choices">
          <legend>This text appears {candidates.length} times. Which one should move?</legend>
          <div className="note-structure-heading-list">
            {candidates.map((range, index) => (
              <label key={range.start} className="note-structure-choice">
                <input type="radio" name="extract-occurrence" checked={chosenIndex === index} onChange={() => setChosenIndex(index)} />
                <span>{occurrenceContext(body, range, OCCURRENCE_CONTEXT_CHARS)}</span>
              </label>
            ))}
          </div>
        </fieldset>
      )}
      <label className="editor-dialog-field">
        <span>New note title</span>
        <input value={title} onChange={(event) => setTypedTitle(event.target.value)} placeholder="Title of the new note" />
      </label>
      {preview && (
        <div className="editor-split-preview">
          <div>
            <strong>This note</strong>
            <pre>
              {preview.textBeforeLink}
              <mark className="note-structure-link-preview">[{linkLabel}] (link)</mark>
              {preview.textAfterLink}
            </pre>
          </div>
          <div>
            <strong>New note</strong>
            <pre>{preview.movedText}</pre>
          </div>
        </div>
      )}
      {extractError && <div className="editor-dialog-error" role="alert">{extractError}</div>}
    </Dialog>
  );
}
