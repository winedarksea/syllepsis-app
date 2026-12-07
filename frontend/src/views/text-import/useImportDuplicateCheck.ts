import { useEffect, useMemo, useRef, useState } from 'react';
import { api } from '../../lib/api';
import type { ImportDuplicateCheckReport, ImportDuplicateMatch } from '../../types';
import type { EditableImportItem } from './previewItemKeys';

/** Re-checking after a title/body edit waits for typing to pause, like the AI re-chunking. */
const RECHECK_AFTER_EDIT_DEBOUNCE_MS = 400;

interface CheckedItem {
  /** The title/body the matches were computed for. */
  textSignature: string;
  matches: ImportDuplicateMatch[];
}

function textSignatureOf(item: EditableImportItem): string {
  return `${item.title}\u0000${item.body}`;
}

/** One line about how complete the check was, or null when it covered everything by meaning. */
export function duplicateCheckCoverageNotice(report: ImportDuplicateCheckReport): string | null {
  if (report.semantic_unavailable_reason) {
    return `Duplicate check compared wording only (${report.semantic_unavailable_reason}).`;
  }
  if (report.items_past_semantic_limit > 0) {
    return `Duplicate check compared wording only for ${report.items_past_semantic_limit} later item${report.items_past_semantic_limit === 1 ? '' : 's'}.`;
  }
  return null;
}

/**
 * "Possibly already in the book" for each preview item: checked when a preview is applied, and
 * again for an item whose title or body is edited (debounced). Results are informational only;
 * nothing is unticked or skipped here.
 */
export function useImportDuplicateCheck(items: EditableImportItem[], previewGeneration: number) {
  const [checkedByKey, setCheckedByKey] = useState<Record<string, CheckedItem>>({});
  const [coverageNotice, setCoverageNotice] = useState<string | null>(null);
  const [checkError, setCheckError] = useState<string | null>(null);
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

  useEffect(() => {
    const isNewPreview = checkedGenerationRef.current !== previewGeneration;
    if (isNewPreview) {
      checkedGenerationRef.current = previewGeneration;
      requestedSignatureRef.current = new Map();
      setCheckedByKey({});
      setCoverageNotice(null);
      setCheckError(null);
    }
    const changedItems = items.filter(
      (item) => requestedSignatureRef.current.get(item.preview_item_key) !== textSignatureOf(item),
    );
    if (changedItems.length === 0) return;

    const sendCheck = () => {
      const requestedSignatures = new Map(
        changedItems.map((item) => [item.preview_item_key, textSignatureOf(item)]),
      );
      requestedSignatures.forEach((signature, key) => requestedSignatureRef.current.set(key, signature));
      api
        .checkTextImportDuplicates(changedItems.map((item) => ({
          item_key: item.preview_item_key,
          title: item.title,
          body: item.body,
        })))
        .then((report) => {
          setCoverageNotice(duplicateCheckCoverageNotice(report));
          setCheckError(null);
          setCheckedByKey((current) => {
            const next = { ...current };
            for (const result of report.items) {
              const signature = requestedSignatures.get(result.item_key);
              // Dropped when the item was edited (or the preview replaced) since the request.
              if (signature === undefined || currentSignatureRef.current.get(result.item_key) !== signature) continue;
              next[result.item_key] = { textSignature: signature, matches: result.matches };
            }
            return next;
          });
        })
        .catch((e) => {
          // Let the next edit (or preview) retry these items.
          requestedSignatures.forEach((signature, key) => {
            if (requestedSignatureRef.current.get(key) === signature) requestedSignatureRef.current.delete(key);
          });
          setCheckError(`Duplicate check failed: ${String(e)}`);
        });
    };
    if (isNewPreview) {
      sendCheck();
      return;
    }
    const debounceTimer = setTimeout(sendCheck, RECHECK_AFTER_EDIT_DEBOUNCE_MS);
    return () => clearTimeout(debounceTimer);
  }, [items, previewGeneration]);

  /** Matches for an item, only while they describe its current text. */
  const matchesFor = (item: EditableImportItem): ImportDuplicateMatch[] => {
    const checked = checkedByKey[item.preview_item_key];
    return checked && checked.textSignature === textSignatureOf(item) ? checked.matches : [];
  };

  return { matchesFor, coverageNotice, checkError };
}
