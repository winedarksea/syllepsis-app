/* eslint-disable react-refresh/only-export-components -- small editor UI pieces with their formatting helpers */
// Presentational pieces of the note editor's chrome: mode switcher, find bar, PIN placeholder,
// character count, and the small formatting helpers they and the toolbar use.

import { useState } from 'react';
import { Icon } from '../components/Icon';
import { usePinLockStore } from '../lib/pinLock';
import type { NoteScreenMode } from '../types';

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

export function NoteModeSwitcher({
  mode,
  disabled,
  onChange,
}: {
  mode: NoteScreenMode;
  disabled: boolean;
  onChange: (mode: NoteScreenMode) => void;
}) {
  if (disabled) return null;
  const modes: NoteScreenMode[] = ['read', 'edit', 'source'];
  return (
    <div className="editor-mode-switcher" role="tablist" aria-label="Note mode">
      {modes.map((candidate) => (
        <button
          key={candidate}
          className={candidate === mode ? 'active' : ''}
          onClick={() => onChange(candidate)}
          aria-pressed={candidate === mode}
        >
          {candidate}
        </button>
      ))}
    </div>
  );
}

export function FindBar({
  pattern,
  matchCount,
  matchIndex,
  onPatternChange,
  onNext,
  onPrevious,
  onClose,
}: {
  pattern: string;
  matchCount: number;
  matchIndex: number;
  onPatternChange: (pattern: string) => void;
  onNext: () => void;
  onPrevious: () => void;
  onClose: () => void;
}) {
  return (
    <div className="editor-find-bar">
      <input
        autoFocus
        value={pattern}
        onChange={(event) => onPatternChange(event.target.value)}
        placeholder="Find in note"
      />
      <span className="editor-find-count">
        {matchCount > 0 ? `${matchIndex + 1}/${matchCount}` : '0/0'}
      </span>
      <button onClick={onPrevious} disabled={matchCount === 0} title="Previous match">
        <Icon name="keyboard_arrow_up" size={16} />
      </button>
      <button onClick={onNext} disabled={matchCount === 0} title="Next match">
        <Icon name="keyboard_arrow_down" size={16} />
      </button>
      <button onClick={onClose} title="Close find">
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
      <button type="button" onClick={unlock} disabled={busy}>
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


export function formatRelativeTime(value: string) {
  const timestamp = new Date(value).getTime();
  if (Number.isNaN(timestamp)) return value;
  const seconds = Math.max(0, Math.round((Date.now() - timestamp) / 1000));
  if (seconds < 60) return 'just now';
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `${minutes}m ago`;
  const hours = Math.round(minutes / 60);
  if (hours < 48) return `${hours}h ago`;
  return `${Math.round(hours / 24)}d ago`;
}
