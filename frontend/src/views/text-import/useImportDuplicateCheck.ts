import { useEffect, useMemo, useRef, useState } from 'react';
import { api } from '../../lib/api';
import type {
  ImportDuplicateCheckReport,
  ImportDuplicateMatch,
  ImportSemanticCoverage,
} from '../../types';
import type { EditableImportItem } from './previewItemKeys';

/** Re-checking after a title/body edit waits for typing to pause, like the AI re-chunking. */
const RECHECK_AFTER_EDIT_DEBOUNCE_MS = 400;
/** Items per check request; kept well under the backend's `item_limit_per_request`. */
export const DUPLICATE_CHECK_PAGE_SIZE = 500;

interface CheckedItem {
  /** The title/body the matches were computed for. */
  textSignature: string;
  matches: ImportDuplicateMatch[];
  coverage: ImportSemanticCoverage;
  /** The response's reason the meaning check did not reach this item, if it did not. */
  unavailableReason: string | null;
  /** Notes not yet embedded when this item was checked by meaning. */
  notesComparedByWordingOnly: number;
}

function textSignatureOf(item: EditableImportItem): string {
  return `${item.title}\u0000${item.body}`;
}

function plural(count: number, noun: string): string {
  return `${count} ${noun}${count === 1 ? '' : 's'}`;
}

/** How complete the check is for the items as they are now, or null when it is complete. */
export function duplicateCheckCoverageNotice(checkedItems: CheckedItem[]): string | null {
  const lines: string[] = [];
  const unavailable = checkedItems.filter((item) => item.coverage === 'unavailable');
  if (unavailable.length > 0) {
    const reason = unavailable.find((item) => item.unavailableReason)?.unavailableReason;
    lines.push(`Duplicate check compared wording only for ${plural(unavailable.length, 'item')}${reason ? ` (${reason})` : ''}.`);
  }
  const pastLimit = checkedItems.filter((item) => item.coverage === 'past_limit').length;
  if (pastLimit > 0) {
    lines.push(`${plural(pastLimit, 'item')} past the meaning-check limit were compared by wording only.`);
  }
  const notesNotEmbedded = Math.max(
    0,
    ...checkedItems.filter((item) => item.coverage === 'checked').map((item) => item.notesComparedByWordingOnly),
  );
  if (notesNotEmbedded > 0) {
    lines.push(`${plural(notesNotEmbedded, 'note')} not yet embedded were compared by wording only.`);
  }
  return lines.length > 0 ? lines.join(' ') : null;
}

/**
 * "Possibly already in the book" for each preview item: checked when a preview is applied, and
 * again for an item whose title or body is edited (debounced). Results are informational only;
 * nothing is unticked or skipped here.
 */
export function useImportDuplicateCheck(items: EditableImportItem[], previewGeneration: number) {
  const [checkedByKey, setCheckedByKey] = useState<Record<string, CheckedItem>>({});
  const [checkError, setCheckError] = useState<string | null>(null);
  /** Names this view's checks to the backend, so a newer preview stops an older one's embedding. */
  const mountIdRef = useRef(`${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`);
  const scopeIdRef = useRef<string | null>(null);
  /** Text last sent per item key (in flight or answered), so an unchanged item is not re-sent. */
  const requestedSignatureRef = useRef(new Map<string, string>());
  /** Current text per item key, read when a response lands to drop answers for edited text. */
  const currentSignatureRef = useRef(new Map<string, string>());
  const checkedGenerationRef = useRef<number | null>(null);

  const currentSignatures = useMemo(
    () => new Map(items.map((item) => [item.preview_item_key, textSignatureOf(item)])),
    [items],
  );
  useEffect(() => { currentSignatureRef.current = currentSignatures; }, [currentSignatures]);

  // Leaving the view stops whatever the backend is still embedding for it.
  useEffect(() => () => {
    if (scopeIdRef.current) api.cancelTextImportDuplicateChecks(scopeIdRef.current).catch(() => undefined);
  }, []);

  useEffect(() => {
    const isNewPreview = checkedGenerationRef.current !== previewGeneration;
    if (isNewPreview) {
      checkedGenerationRef.current = previewGeneration;
      requestedSignatureRef.current = new Map();
      setCheckedByKey({});
      setCheckError(null);
    }
    const changedItems = items.filter(
      (item) => requestedSignatureRef.current.get(item.preview_item_key) !== textSignatureOf(item),
    );
    if (changedItems.length === 0) return;

    const generation = previewGeneration;
    const scopeId = `${mountIdRef.current}:${generation}`;
    const isGenerationStale = () => checkedGenerationRef.current !== generation;

    const applyReport = (report: ImportDuplicateCheckReport, requestedSignatures: Map<string, string>) => {
      setCheckedByKey((current) => {
        const next = { ...current };
        for (const result of report.items) {
          const signature = requestedSignatures.get(result.item_key);
          // Dropped when the item was edited since the request.
          if (signature === undefined || currentSignatureRef.current.get(result.item_key) !== signature) continue;
          next[result.item_key] = {
            textSignature: signature,
            matches: result.matches,
            coverage: result.semantic_coverage,
            unavailableReason: report.semantic_unavailable_reason ?? null,
            notesComparedByWordingOnly: report.notes_compared_by_wording_only,
          };
        }
        return next;
      });
    };

    const sendCheck = async () => {
      scopeIdRef.current = scopeId;
      for (let start = 0; start < changedItems.length; start += DUPLICATE_CHECK_PAGE_SIZE) {
        if (isGenerationStale()) return;
        const page = changedItems.slice(start, start + DUPLICATE_CHECK_PAGE_SIZE);
        const requestedSignatures = new Map(page.map((item) => [item.preview_item_key, textSignatureOf(item)]));
        requestedSignatures.forEach((signature, key) => requestedSignatureRef.current.set(key, signature));
        try {
          const report = await api.checkTextImportDuplicates(scopeId, page.map((item) => ({
            item_key: item.preview_item_key,
            title: item.title,
            body: item.body,
          })));
          // A late answer for a replaced preview must not touch the new one.
          if (isGenerationStale()) return;
          setCheckError(null);
          applyReport(report, requestedSignatures);
        } catch (e) {
          if (isGenerationStale()) return;
          // Let the next edit (or preview) retry these items.
          requestedSignatures.forEach((signature, key) => {
            if (requestedSignatureRef.current.get(key) === signature) requestedSignatureRef.current.delete(key);
          });
          setCheckError(`Duplicate check failed: ${String(e)}`);
        }
      }
    };
    if (isNewPreview) {
      void sendCheck();
      return;
    }
    const debounceTimer = setTimeout(() => void sendCheck(), RECHECK_AFTER_EDIT_DEBOUNCE_MS);
    return () => clearTimeout(debounceTimer);
  }, [items, previewGeneration]);

  /** Results that still describe the current text of an item in the preview. */
  const currentChecks = useMemo(
    () => items
      .map((item) => checkedByKey[item.preview_item_key])
      .filter((checked, position): checked is CheckedItem =>
        checked !== undefined && checked.textSignature === textSignatureOf(items[position])),
    [checkedByKey, items],
  );
  const coverageNotice = useMemo(() => duplicateCheckCoverageNotice(currentChecks), [currentChecks]);

  /** Matches for an item, only while they describe its current text. */
  const matchesFor = (item: EditableImportItem): ImportDuplicateMatch[] => {
    const checked = checkedByKey[item.preview_item_key];
    return checked && checked.textSignature === textSignatureOf(item) ? checked.matches : [];
  };

  return { matchesFor, coverageNotice, checkError };
}
