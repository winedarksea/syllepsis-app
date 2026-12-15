// Whether an AI fact-check still describes the note. Core records the SHA-256 of the body text a
// check read (`fact_checked_text_sha256`, note_body_sha256_hex in app/llm.rs); comparing it with
// the note's text tells the writer when an edit means the check has to be run again. The whole
// body is compared: a check does not record which claim it was about.

import { useEffect, useState } from 'react';
import { formatDateTime } from '../lib/formatDate';
import type { CommentarySummary } from '../types';

const FACT_CHECK_FRESHNESS_CONFIG = {
  /** Hashing waits for typing to pause. */
  rehashDebounceMilliseconds: 400,
} as const;

/** `unknown`: the check recorded no hash (an older build), or the text is not hashed yet. */
export type FactCheckFreshness = 'current' | 'text_changed' | 'unknown';

async function sha256Hex(text: string): Promise<string> {
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text));
  return Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, '0')).join('');
}

/** A check of the note itself. A check that approves a proposal read the proposal's text instead,
 * and the apply gate compares that one. */
export function isFactCheckOfNote(item: CommentarySummary): boolean {
  return item.metadata.kind === 'fact_check' && !item.metadata.approves_commentary_id && !item.sealed;
}

/** The hash of `text`, or null without a text, until it is known, or where the webview cannot hash. */
export function useTextSha256(text: string | null, enabled: boolean): string | null {
  const [hash, setHash] = useState<string | null>(null);
  useEffect(() => {
    if (!enabled || text === null) return undefined;
    let cancelled = false;
    const timer = setTimeout(() => {
      sha256Hex(text)
        .then((nextHash) => { if (!cancelled) setHash(nextHash); })
        // No hash means freshness stays "unknown", which is shown as a date without a claim.
        .catch((error) => { if (!cancelled) { setHash(null); console.error('could not hash the note text', error); } });
    }, hash === null ? 0 : FACT_CHECK_FRESHNESS_CONFIG.rehashDebounceMilliseconds);
    return () => { cancelled = true; clearTimeout(timer); };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- `hash` only picks the first delay
  }, [enabled, text]);
  return enabled && text !== null ? hash : null;
}

export function factCheckFreshness(item: CommentarySummary, currentTextSha256: string | null): FactCheckFreshness {
  const checkedHash = item.metadata.fact_checked_text_sha256;
  if (!checkedHash || currentTextSha256 === null) return 'unknown';
  return checkedHash === currentTextSha256 ? 'current' : 'text_changed';
}

export function factCheckDateText(item: CommentarySummary): string {
  return `Checked ${formatDateTime(item.created, 'day')}`;
}

export const FACT_CHECK_STALE_BADGE = 'Text changed: check again';

/** The sentence shown with an opened fact-check. */
export function factCheckFreshnessNotice(item: CommentarySummary, freshness: FactCheckFreshness): string {
  const checked = `${factCheckDateText(item)}${item.metadata.model ? ` by ${item.metadata.model}` : ''}.`;
  const suggestion = 'This is an AI suggestion, not verification.';
  switch (freshness) {
    case 'current': return `${checked} The note’s text has not changed since. ${suggestion}`;
    case 'text_changed': return `${checked} The note’s text has changed since, so run Fact-check again before relying on this.`;
    case 'unknown': return `${checked} ${suggestion}`;
  }
}
