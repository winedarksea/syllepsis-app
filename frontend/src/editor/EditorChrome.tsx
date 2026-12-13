/* eslint-disable react-refresh/only-export-components -- small editor UI pieces with their formatting helpers */
// Presentational pieces of the note editor's chrome: find bar, PIN placeholder,
// character count, and the small formatting helpers they and the toolbar use.

import { useEffect, useRef, useState } from 'react';
import { Icon } from '../components/Icon';
import { usePinLockStore } from '../lib/pinLock';

export function activityLabel(kind: string) {
  if (kind === 'external_update') return 'External update';
  if (kind === 'remote_loro_merge') return 'Remote Loro merge';
  if (kind === 'conflict_detected') return 'Conflict copy';
  return kind.replaceAll('_', ' ');
}

export function isImageObjectType(type: string) {
  return type === 'picture' || type === 'drawing';
}

export function displayNeighbor(neighbor: { title: string; summary: string }) {
  return neighbor.title || neighbor.summary || '(untitled)';
}

export function centerTextareaSelection(textarea: HTMLTextAreaElement, text: string, offset: number) {
  const markerTop = measureTextareaOffsetTop(textarea, text, offset);
  textarea.scrollTop = Math.max(0, markerTop - textarea.clientHeight / 2);
}

function measureTextareaOffsetTop(textarea: HTMLTextAreaElement, text: string, offset: number): number {
  const style = getComputedStyle(textarea);
  const mirror = document.createElement('div');
  const marker = document.createElement('span');
  const before = text.slice(0, offset);

  mirror.style.position = 'fixed';
  mirror.style.left = '-10000px';
  mirror.style.top = '0';
  mirror.style.visibility = 'hidden';
  mirror.style.width = `${textarea.clientWidth}px`;
  mirror.style.boxSizing = style.boxSizing;
  mirror.style.padding = style.padding;
  mirror.style.border = style.border;
  mirror.style.font = style.font;
  mirror.style.letterSpacing = style.letterSpacing;
  mirror.style.lineHeight = style.lineHeight;
  mirror.style.whiteSpace = 'pre-wrap';
  mirror.style.overflowWrap = 'break-word';
  mirror.style.wordBreak = style.wordBreak;
  mirror.style.tabSize = style.tabSize;

  mirror.append(document.createTextNode(before));
  marker.textContent = text[offset] ?? '.';
  mirror.append(marker);
  document.body.append(mirror);
  const top = marker.offsetTop;
  mirror.remove();
  return top;
}

/** "2 of 5"; "No matches" once something is typed; nothing for an empty pattern. */
export function findMatchCountLabel(pattern: string, matchCount: number, matchIndex: number): string {
  if (matchCount > 0) return `${matchIndex + 1} of ${matchCount}`;
  return pattern.trim() ? 'No matches' : '';
}

export function FindBar({
  pattern,
  matchCount,
  matchIndex,
  autoFocus = true,
  focusRequest = 0,
  onPatternChange,
  onNext,
  onPrevious,
  onClose,
}: {
  pattern: string;
  matchCount: number;
  matchIndex: number;
  /** False when Find opens on a search passage: the reader came to read, not to type. */
  autoFocus?: boolean;
  /** Each new value focuses the input: Cmd/Ctrl+F on a bar that is already open (and so never
   * re-mounts to autofocus), such as one a search passage opened unfocused. */
  focusRequest?: number;
  onPatternChange: (pattern: string) => void;
  onNext: () => void;
  onPrevious: () => void;
  onClose: () => void;
}) {
  const inputRef = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (focusRequest === 0) return;
    inputRef.current?.focus();
    inputRef.current?.select();
  }, [focusRequest]);
  return (
    <div className="editor-find-bar">
      <input
        ref={inputRef}
        autoFocus={autoFocus}
        aria-label="Find in note"
        value={pattern}
        onChange={(event) => onPatternChange(event.target.value)}
        placeholder="Find in note"
      />
      <span className="editor-find-count" role="status">
        {findMatchCountLabel(pattern, matchCount, matchIndex)}
      </span>
      <button onClick={onPrevious} disabled={matchCount === 0} title="Previous match" aria-label="Previous match">
        <Icon name="keyboard_arrow_up" size={16} />
      </button>
      <button onClick={onNext} disabled={matchCount === 0} title="Next match" aria-label="Next match">
        <Icon name="keyboard_arrow_down" size={16} />
      </button>
      <button onClick={onClose} title="Close find" aria-label="Close find">
        <Icon name="close" size={16} />
      </button>
    </div>
  );
}

// PIN-locked notes (privacy-security.md "PIN-Locked Notes"): shown instead of the summary/body
// editors while the note is locked and the session hasn't decrypted it. Unlocking here is the
// same shared modal used everywhere else (Editor's own load effect re-fetches the note once the
// session flips to unlocked, so there's nothing else for this component to do after the click).
export function PinLockedPlaceholder() {
  const hint = usePinLockStore((s) => s.status?.hint);
  const requestUnlock = usePinLockStore((s) => s.requestUnlock);
  const [busy, setBusy] = useState(false);

  const unlock = async () => {
    setBusy(true);
    try {
      await requestUnlock();
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="editor-body-wrap editor-pinlock-placeholder">
      <Icon name="lock" size={28} />
      <p>This note's summary and body are PIN-locked.</p>
      {hint && <p className="editor-pinlock-hint">Hint: {hint}</p>}
      <button type="button" className="btn btn--primary" onClick={unlock} disabled={busy}>
        {busy ? 'Unlocking…' : 'Unlock'}
      </button>
    </div>
  );
}

export function BodyStats({ count, visible }: { count: number | null; visible: boolean }) {
  if (!visible || count === null) return null;
  const cls = count > 8000 ? ' warning' : count > 6500 ? ' caution' : '';
  return (
    <span className={`editor-body-stats${cls}`}>
      {count.toLocaleString()} chars
    </span>
  );
}
