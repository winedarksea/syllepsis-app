// Split-at-offset dialog with a two-pane preview. Like MergeDialog, it stays open until the split
// succeeds and shows the error text when core refuses (locked note, failed save).

import { useRef, useState } from 'react';
import { Dialog } from '../components/Dialog';
import { useDiscardGuardedClose } from '../components/useDiscardGuardedClose';
import { snapToCodePointBoundary, utf16IndexToUtf8ByteOffset } from './splitOffset';

const DISCARD_SPLIT_SETTINGS_MESSAGE = 'Discard the split offset and title you entered?';

/** Resolves to an error message, or null once the split succeeded. `splitAtUtf8Byte` is the
 *  UTF-8 byte offset core expects, converted from the UTF-16 index the preview slices at. */
export type SplitRunner = (splitAtUtf8Byte: number, secondTitle?: string) => Promise<string | null>;

export function SplitDialog({
  body,
  defaultOffset,
  onClose,
  onSplit,
}: {
  body: string;
  defaultOffset: number;
  onClose: () => void;
  onSplit: SplitRunner;
}) {
  const offsetInputRef = useRef<HTMLInputElement>(null);
  const [offset, setOffset] = useState(String(defaultOffset));
  const [secondTitle, setSecondTitle] = useState('');
  const [splitting, setSplitting] = useState(false);
  const [splitError, setSplitError] = useState<string | null>(null);
  const splitAt = snapToCodePointBoundary(body, Number.parseInt(offset, 10) || 0);
  const first = body.slice(0, splitAt).trimEnd();
  const second = body.slice(splitAt).trimStart();

  const closeUnlessEdited = useDiscardGuardedClose({
    hasUnsavedInput: offset !== String(defaultOffset) || secondTitle.trim() !== '',
    onClose,
    discardMessage: DISCARD_SPLIT_SETTINGS_MESSAGE,
  });

  const runSplit = async () => {
    setSplitting(true);
    setSplitError(null);
    const error = await onSplit(utf16IndexToUtf8ByteOffset(body, splitAt), secondTitle.trim() || undefined);
    setSplitting(false);
    if (error) setSplitError(error);
    else onClose();
  };

  return (
    <Dialog
      open
      onClose={closeUnlessEdited}
      // Mid-split the result (or its refusal) must be seen.
      dismissible={!splitting}
      title="Split note"
      size="lg"
      className="editor-split-dialog"
      initialFocusRef={offsetInputRef}
      actions={<>
        <button className="btn" onClick={closeUnlessEdited} disabled={splitting}>Cancel</button>
        <button
          className="btn btn--primary"
          disabled={!second.trim() || splitting}
          onClick={() => void runSplit()}
        >
          {splitting ? 'Splitting…' : 'Split note'}
        </button>
      </>}
    >
      <label className="editor-dialog-field">
        <span>Character offset</span>
        <input ref={offsetInputRef} value={offset} onChange={(event) => setOffset(event.target.value)} inputMode="numeric" />
      </label>
      <label className="editor-dialog-field">
        <span>Second note title</span>
        <input value={secondTitle} onChange={(event) => setSecondTitle(event.target.value)} placeholder="Optional" />
      </label>
      <div className="editor-split-preview">
        <div>
          <strong>First note</strong>
          <pre>{first || '(empty)'}</pre>
        </div>
        <div>
          <strong>Second note</strong>
          <pre>{second || '(empty)'}</pre>
        </div>
      </div>
      {splitError && <div className="editor-dialog-error" role="alert">{splitError}</div>}
    </Dialog>
  );
}
