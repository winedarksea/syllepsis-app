import { useCallback, useMemo, useState } from 'react';
import { api } from '../../lib/api';
import { Icon } from '../../components/Icon';
import type { TextImportPreviewItem } from '../../types';
import { keySuggestionsByItem, type KeyedCategorySuggestion } from './previewItemKeys';

/** Upper bound on keyword suggestions requested per run. */
const MAX_CATEGORY_SUGGESTIONS = 12;

interface CategorySuggestPanelProps {
  items: TextImportPreviewItem[];
  /** Stable key of each entry in `items` (same order). */
  itemKeys: string[];
  existingCategories: string[];
  /** Add `name` to the `categories` of the items with these stable keys. */
  onApply: (name: string, itemKeys: string[]) => void;
  onError: (message: string) => void;
}

/**
 * Deterministic keyword category suggestions over the current preview. Suggestions are computed
 * on demand (the preview can be large) and applied in bulk to every matching item.
 */
export function CategorySuggestPanel({ items, itemKeys, existingCategories, onApply, onError }: CategorySuggestPanelProps) {
  const [suggestions, setSuggestions] = useState<KeyedCategorySuggestion[] | null>(null);
  const [dismissed, setDismissed] = useState<Set<string>>(new Set());
  const [applied, setApplied] = useState<Set<string>>(new Set());
  const [busy, setBusy] = useState(false);

  const run = useCallback(async () => {
    setBusy(true);
    const itemKeysAtRequest = itemKeys;
    try {
      const raw = await api.suggestTextImportCategories(items, MAX_CATEGORY_SUGGESTIONS);
      setSuggestions(keySuggestionsByItem(raw, itemKeysAtRequest));
      setDismissed(new Set());
      setApplied(new Set());
    } catch (e) {
      onError(String(e));
    } finally {
      setBusy(false);
    }
  }, [itemKeys, items, onError]);

  const presentKeys = useMemo(() => new Set(itemKeys), [itemKeys]);
  const visible = (suggestions ?? [])
    .filter((s) => !dismissed.has(s.name))
    .map((s) => ({ ...s, itemKeys: s.itemKeys.filter((key) => presentKeys.has(key)) }))
    .filter((s) => s.itemKeys.length > 0);

  return (
    <section className="ti-subpanel">
      <div className="ti-subpanel-header">
        <h4>Category suggestions</h4>
        <button className="btn" disabled={busy || items.length === 0} onClick={run}>
          <Icon name="label" size={17} />
          <span>{suggestions ? 'Refresh' : 'Suggest categories'}</span>
        </button>
      </div>

      {suggestions !== null && visible.length === 0 && (
        <p className="ti-subtitle">No recurring terms stood out. Try after editing titles, or add categories per note.</p>
      )}

      {visible.length > 0 && (
        <ul className="ti-suggestion-list">
          {visible.map((suggestion) => {
            const exists = existingCategories.includes(suggestion.name);
            const wasApplied = applied.has(suggestion.name);
            const count = suggestion.itemKeys.length;
            return (
              <li key={suggestion.name} className="ti-suggestion">
                <span className="ti-chip ti-chip-primary">#{suggestion.name}</span>
                <span className="ti-suggestion-meta">
                  {count} note{count === 1 ? '' : 's'}
                  {' · '}score {suggestion.score.toFixed(1)}
                  {exists && <span className="ti-suggestion-exists"> · already exists</span>}
                </span>
                <button
                  className="btn btn--sm"
                  disabled={wasApplied}
                  onClick={() => {
                    onApply(suggestion.name, suggestion.itemKeys);
                    setApplied((current) => new Set(current).add(suggestion.name));
                  }}
                >
                  {wasApplied ? 'Applied' : `Apply to ${count}`}
                </button>
                <button
                  className="btn btn--icon ti-icon-btn"
                  onClick={() => setDismissed((current) => new Set(current).add(suggestion.name))}
                  title="Dismiss suggestion"
                >
                  <Icon name="close" size={15} />
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}
