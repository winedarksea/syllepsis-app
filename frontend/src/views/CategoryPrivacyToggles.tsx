// Category privacy toggles (decision 8). "Hide category" hides only the category itself
// (sidebar, search facets); "Hide tagged notes" bulk-hides its notes, so it asks for
// confirmation with the number of notes it will hide. Each toggle saves immediately through its
// own command rather than through the category editor's Save.
import { useState } from 'react';
import { api } from '../lib/api';
import { requestConfirmation } from '../lib/confirmDialogStore';
import { hideTaggedNotesConfirmMessage } from '../lib/categoryPrivacyText';
import type { Category } from '../types';

export function CategoryPrivacyToggles({ cat, onChanged }: { cat: Category; onChanged: () => Promise<void> }) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const run = async (change: () => Promise<boolean>) => {
    setBusy(true);
    setError(null);
    try {
      if (await change()) await onChanged();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const toggleCategoryHidden = (hidden: boolean) => run(async () => {
    await api.setCategoryHidden(cat.name, hidden);
    return true;
  });

  const toggleHideTaggedNotes = (hide: boolean) => run(async () => {
    if (hide) {
      const noteCount = await api.categoryTaggedNoteCount(cat.name);
      const confirmed = await requestConfirmation({
        message: hideTaggedNotesConfirmMessage(cat.name, noteCount),
        confirmLabel: 'Hide notes',
      });
      if (!confirmed) return false;
    }
    await api.setCategoryHideTaggedNotes(cat.name, hide);
    return true;
  });

  return (
    <div className="cv-edit-field">
      <span>Privacy</span>
      <label className="cv-edit-check">
        <input
          type="checkbox"
          checked={!!cat.hidden}
          disabled={busy}
          onChange={(e) => void toggleCategoryHidden(e.target.checked)}
        />
        Hide this category from the sidebar and search facets (its notes stay visible)
      </label>
      <label className="cv-edit-check">
        <input
          type="checkbox"
          checked={!!cat.hide_tagged_notes}
          disabled={busy}
          onChange={(e) => void toggleHideTaggedNotes(e.target.checked)}
        />
        Hide notes tagged with this category
      </label>
      {error && <div className="cv-error" role="alert">{error}</div>}
    </div>
  );
}
