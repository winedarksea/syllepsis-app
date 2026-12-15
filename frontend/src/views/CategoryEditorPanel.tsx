// The category page's editor: display name, icon, heading level, location and privacy, plus the
// embedding coverage, which is upkeep and so stays out of the page header.

import { useEffect, useState } from 'react';
import { api } from '../lib/api';
import { WorldLocationHelper } from '../components/WorldLocationHelper';
import { CategoryPrivacyToggles } from './CategoryPrivacyToggles';
import type { Category, CategoryEmbeddingStats } from '../types';

const HEADING_LEVELS = [1, 2, 3, 4, 5, 6];

function embeddingCoverageText(stats: CategoryEmbeddingStats): string {
  if (stats.total_notes === 0) return 'No notes to embed';
  return `${stats.embedded_notes} of ${stats.total_notes} notes embedded · category vector ${stats.has_vector ? 'ready' : 'missing'}`;
}

export function CategoryEditorPanel({ cat, onSave, onCancel, onPrivacyChanged }: {
  cat: Category;
  onSave: (updated: Category) => Promise<void>;
  onCancel: () => void;
  onPrivacyChanged: () => Promise<void>;
}) {
  const [longName, setLongName] = useState(cat.long_name || '');
  const [icon, setIcon] = useState(cat.icon || '');
  const [headingLevel, setHeadingLevel] = useState(cat.heading_level || 2);
  const [location, setLocation] = useState(cat.location || '');
  const [busy, setBusy] = useState(false);
  // Kept local so a failed save leaves the editor open with the user's edits and the reason visible.
  const [saveError, setSaveError] = useState<string | null>(null);

  const [embeddingStats, setEmbeddingStats] = useState<CategoryEmbeddingStats | null>(null);
  useEffect(() => {
    let cancelled = false;
    api.categoryEmbeddingStats(cat.name)
      .then((stats) => { if (!cancelled) setEmbeddingStats(stats); })
      .catch(() => { if (!cancelled) setEmbeddingStats(null); });
    return () => { cancelled = true; };
  }, [cat.name]);

  const submit = async () => {
    setBusy(true);
    setSaveError(null);
    try {
      const updated: Category = {
        ...cat,
        long_name: longName.trim() || cat.name,
        icon: icon.trim() || undefined,
        heading_level: headingLevel,
        location: location.trim() || undefined,
      };
      await api.createCategory(updated);
      // Awaited so a failed category reload is reported here instead of as an unhandled rejection.
      await onSave(updated);
    } catch (e) {
      setSaveError(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="cv-edit-panel">
      <h3 className="cv-edit-title">Edit category</h3>
      <div className="cv-edit-field">
        <span>Hashtag name (read-only)</span>
        <div className="cv-edit-readonly">#{cat.name}</div>
      </div>
      <label className="cv-edit-field">
        <span>Display name</span>
        <input value={longName} onChange={(e) => setLongName(e.target.value)} placeholder={cat.name} />
      </label>
      <label className="cv-edit-field">
        <span>Icon (emoji or text)</span>
        <input value={icon} onChange={(e) => setIcon(e.target.value)} placeholder="📚" maxLength={4} />
        {icon && <span className="cv-edit-icon-preview">{icon}</span>}
      </label>
      <label className="cv-edit-field">
        <span>Heading level in book view</span>
        <select value={headingLevel} onChange={(e) => setHeadingLevel(Number(e.target.value))}>
          {HEADING_LEVELS.map((l) => <option key={l} value={l}>H{l}</option>)}
        </select>
      </label>
      <div className="cv-edit-field">
        <span>Location token</span>
        <input
          value={location}
          onChange={(e) => setLocation(e.target.value)}
          placeholder="e.g. earth/47.6,-122.3"
        />
        <WorldLocationHelper onApply={setLocation} />
      </div>
      <CategoryPrivacyToggles cat={cat} onChanged={onPrivacyChanged} />
      {embeddingStats && (
        <div className="cv-edit-field">
          <span>Search embeddings</span>
          <div className="cv-embedding-stats">{embeddingCoverageText(embeddingStats)}</div>
        </div>
      )}
      {saveError && <div className="cv-error" role="alert">{saveError}</div>}
      <div className="cv-edit-actions">
        <button className="btn" onClick={onCancel} disabled={busy}>Cancel</button>
        <button className="btn btn--primary" onClick={submit} disabled={busy}>
          {busy ? 'Saving…' : 'Save'}
        </button>
      </div>
    </div>
  );
}
