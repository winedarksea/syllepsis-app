// What a "Compare with draft" change does to the draft section, for the preview shown before it is
// applied: the section's text around the change, with what goes out and what comes in.

import type { DraftChangeRequest } from './applyDraftChange';
import { asOwnBlocks, type DraftSnapshot } from './draftPassageTarget';

export interface DraftChangePreview {
  before: string;
  removed: string;
  added: string;
  after: string;
  /** False when the place in the section could not be told: only the change itself is shown. */
  hasContext: boolean;
}

export function draftChangePreview(snapshot: DraftSnapshot, request: DraftChangeRequest): DraftChangePreview {
  const removed = request.kind === 'replace' ? snapshot.selectedText : '';
  const insertionPoint = snapshot.insertionPoint;
  const cut = request.kind === 'insert'
    ? insertionPoint === null ? null : { start: insertionPoint, end: insertionPoint }
    : snapshot.spanInSection;
  if (!cut) return { before: '', removed, added: request.markdown, after: '', hasContext: false };
  const before = snapshot.sectionText.slice(0, cut.start);
  const after = snapshot.sectionText.slice(cut.end);
  const added = request.kind === 'insert' ? asOwnBlocks(before, request.markdown, after) : request.markdown;
  return { before, removed, added, after, hasContext: true };
}
