// Split-at-offset dialog with a two-pane preview. Like MergeDialog, it stays open until the split
// succeeds and shows the error text when core refuses (locked note, failed save).

import { useState } from 'react';
import { Icon } from '../components/Icon';
import { snapToCodePointBoundary, utf16IndexToUtf8ByteOffset } from './splitOffset';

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
  const [offset, setOffset] = useState(String(defaultOffset));
  const [secondTitle, setSecondTitle] = useState('');
  const [splitting, setSplitting] = useState(false);
  const [splitError, setSplitError] = useState<string | null>(null);
  const splitAt = snapToCodePointBoundary(body, Number.parseInt(offset, 10) || 0);
  const first = body.slice(0, splitAt).trimEnd();
  const second = body.slice(splitAt).trimStart();

  const runSplit = async () => {
    setSplitting(true);
    setSplitError(null);
    const error = await onSplit(utf16IndexToUtf8ByteOffset(body, splitAt), secondTitle.trim() || undefined);
    setSplitting(false);
    if (error) setSplitError(error);
    else onClose();
  };

  return (
    <div className="editor-dialog-backdrop" role="presentation" onClick={splitting ? undefined : onClose}>
      <div className="editor-dialog editor-split-dialog" role="dialog" aria-modal="true" onClick={(event) => event.stopPropagation()}>
        <div className="editor-dialog-header">
          <h3>Split note</h3>
          <button onClick={onClose} aria-label="Close" disabled={splitting}><Icon name="close" size={16} /></button>
        </div>
        <div className="editor-dialog-body">
          <label className="editor-dialog-field">
            <span>Character offset</span>
            <input value={offset} onChange={(event) => setOffset(event.target.value)} inputMode="numeric" autoFocus />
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
        </div>
        <div className="editor-dialog-actions">
          <button className="picker-btn picker-btn-secondary" onClick={onClose} disabled={splitting}>Cancel</button>
          <button
            className="picker-btn picker-btn-primary"
            disabled={!second.trim() || splitting}
            onClick={() => void runSplit()}
          >
            {splitting ? 'Splitting…' : 'Split note'}
          </button>
        </div>
      </div>
    </div>
  );
}
