// Shows all notes assigned to a single category. Reads all visible notes filtered client-side.
// Notes a category hides (hide_tagged_notes) are never listed here; only their count is shown so
// the page doesn't look empty. They stay reachable from the hidden-notes view.
// Includes an inline category editor for icon, long name, heading level, and location.

import { useCallback, useEffect, useRef, useState } from 'react';
import { api, LIST_BODY_PREVIEW_MAX_CHARS } from '../lib/api';
import { currentBookChangeMarks, runDeferredRevalidation } from '../lib/bookChangeMarks';
import { patchSavedNotesIntoList, peekHeldListView } from '../lib/heldListViewStore';
import { useHeldListView } from '../lib/useHeldListView';
import { requestConfirmation } from '../lib/confirmDialogStore';
import { displayTitle } from '../lib/utils';
import { useStore } from '../lib/store';
import { Icon } from '../components/Icon';
import { PageHeader } from '../components/PageHeader';
import type { OverflowMenuEntry } from '../components/OverflowMenu';
import { WorldLocationHelper } from '../components/WorldLocationHelper';
import { CategoryPrivacyToggles } from './CategoryPrivacyToggles';
import type { NoteDto, Category, CategoryEmbeddingStats } from '../types';
import './CategoryView.css';

const HEADING_LEVELS = [1, 2, 3, 4, 5, 6];

/** What a category page keeps while the editor is open (keyed by category name). */
interface HeldCategoryViewState {
  notes: NoteDto[];
  hiddenNoteCount: number;
  embeddingStats: CategoryEmbeddingStats | null;
}

function peekHeldCategoryView(category: string | null) {
  if (!category) return null;
  return peekHeldListView<HeldCategoryViewState>('category', category, useStore.getState().book?.path ?? null);
}

function CategoryEditor({ cat, onSave, onCancel, onPrivacyChanged }: {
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
      {saveError && <div className="cv-error" role="alert">{saveError}</div>}
      <div className="cv-edit-actions">
        <button className="cv-edit-btn" onClick={onCancel} disabled={busy}>Cancel</button>
        <button className="cv-edit-btn cv-edit-btn-primary" onClick={submit} disabled={busy}>
          {busy ? 'Saving…' : 'Save'}
        </button>
      </div>
    </div>
  );
}

export function CategoryView() {
  const { activeCategory, openEditor, categories, setCategories, setActiveCategory, setView } = useStore();
  // Read once on mount; `useHeldListView` below holds the latest state again on unmount.
  const [heldAtMount] = useState(() => peekHeldCategoryView(activeCategory));
  const [notes, setNotes] = useState<NoteDto[]>(() => (
    heldAtMount
      ? patchSavedNotesIntoList(heldAtMount.state.notes, heldAtMount.savedNotes, LIST_BODY_PREVIEW_MAX_CHARS)
      : []
  ));
  const [hiddenNoteCount, setHiddenNoteCount] = useState(heldAtMount?.state.hiddenNoteCount ?? 0);
  const [loadedForCategory, setLoadedForCategory] = useState<string | null>(heldAtMount ? activeCategory : null);
  const [error, setError] = useState<string | null>(null);
  const [editing, setEditing] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [embeddingStats, setEmbeddingStats] = useState<CategoryEmbeddingStats | null>(
    heldAtMount?.state.embeddingStats ?? null,
  );

  const cat = categories.find((c) => c.name === activeCategory) ?? null;

  const loading = !!activeCategory && loadedForCategory !== activeCategory;
  const { attachScrollElement, recordShownStateFreshAsOf } = useHeldListView<HeldCategoryViewState>({
    view: 'category',
    key: activeCategory ?? '',
    snapshot: { notes, hiddenNoteCount, embeddingStats },
    ready: !!activeCategory && !loading && error === null,
  });

  const refresh = useCallback(() => {
    if (!activeCategory) return;
    const marksAtStart = currentBookChangeMarks();
    // Cards show only a short slice of each body, so bodies arrive as previews.
    Promise.all([api.listNotePreviews(), api.categoryHiddenNoteCount(activeCategory)])
      .then(([visible, hiddenCount]) => {
        recordShownStateFreshAsOf(marksAtStart);
        setHiddenNoteCount(hiddenCount);
        const filtered = visible.filter((n) => n.categories.includes(activeCategory));
        setNotes(filtered.sort((a, b) =>
          b.metadata.dates.updated.localeCompare(a.metadata.dates.updated)
        ));
        setError(null);
        setLoadedForCategory(activeCategory);
      })
      .catch((e) => {
        setError(String(e));
        setLoadedForCategory(activeCategory);
      });
  }, [activeCategory, recordShownStateFreshAsOf]);

  const refreshEmbeddingStats = useCallback(() => {
    if (!activeCategory) { setEmbeddingStats(null); return; }
    api.categoryEmbeddingStats(activeCategory)
      .then(setEmbeddingStats)
      .catch(() => setEmbeddingStats(null));
  }, [activeCategory]);

  // Back from the editor shows the held page at once: no refetch when nothing changed, else the
  // saved notes are patched in and the page revalidated once idle (cancelled if a note is opened
  // first). Another category, chosen while mounted, loads as usual.
  const refreshAtMountRef = useRef(refresh);
  useEffect(() => {
    if (heldAtMount && refresh === refreshAtMountRef.current) {
      return heldAtMount.changed
        ? runDeferredRevalidation(() => { refresh(); refreshEmbeddingStats(); })
        : undefined;
    }
    refresh();
    refreshEmbeddingStats();
  }, [heldAtMount, refresh, refreshEmbeddingStats]);
  useEffect(() => { setEditing(false); }, [activeCategory]);


  const handleSave = useCallback(async () => {
    const cats = await api.allCategories();
    setCategories(cats);
    setEditing(false);
  }, [setCategories]);

  // A privacy toggle changes which notes are hidden: reload categories and the note list, but
  // keep the editor open.
  const handlePrivacyChanged = useCallback(async () => {
    setCategories(await api.allCategories());
    refresh();
  }, [refresh, setCategories]);

  const handleDelete = useCallback(async () => {
    if (!activeCategory || notes.length > 0 || hiddenNoteCount > 0 || deleting) return;
    const confirmed = await requestConfirmation({
      message: `Delete the empty category #${activeCategory}? This cannot be undone.`,
      confirmLabel: 'Delete category',
      destructive: true,
    });
    if (!confirmed) return;
    setDeleting(true);
    setError(null);
    try {
      await api.deleteCategory(activeCategory);
      const cats = await api.allCategories();
      setCategories(cats);
      setActiveCategory(null);
      setView('unsorted');
    } catch (e) {
      setError(String(e));
    } finally {
      setDeleting(false);
    }
  }, [activeCategory, deleting, hiddenNoteCount, notes.length, setActiveCategory, setCategories, setView]);

  if (!activeCategory) {
    return <div className="cv-state">Select a category from the sidebar.</div>;
  }

  if (loading) return <div className="cv-state">Loading…</div>;
  if (error) return <div className="cv-state cv-error">{error}</div>;

  const embeddingLabel = embeddingStats
    ? embeddingStats.total_notes === 0
      ? '0/0 notes embedded'
      : `${embeddingStats.embedded_notes}/${embeddingStats.total_notes} notes embedded · vector ${embeddingStats.has_vector ? '✓' : '✗'}`
    : null;

  const categoryHasNotes = notes.length > 0 || hiddenNoteCount > 0;
  const categoryHeaderActions: OverflowMenuEntry[] = [
    {
      key: 'edit',
      label: editing ? 'Close category editor' : 'Edit category',
      icon: editing ? 'close' : 'edit',
      onSelect: () => setEditing((open) => !open),
      ariaExpanded: editing,
    },
    {
      key: 'delete',
      label: 'Delete category',
      icon: 'delete',
      danger: true,
      onSelect: handleDelete,
      disabled: !cat || categoryHasNotes || deleting,
      title: categoryHasNotes ? 'Only empty categories can be deleted' : 'Delete empty category',
    },
  ];

  return (
    <div className="cv-root">
      <PageHeader
        icon={cat?.icon ? <span className="cv-icon">{cat.icon}</span> : undefined}
        title={
          <>
            {cat?.long_name || activeCategory}
            <span className="cv-count">{notes.length} note{notes.length !== 1 ? 's' : ''}</span>
          </>
        }
        secondary={
          <>
            <span className="cv-hashtag">#{activeCategory}</span>
            {cat?.heading_level && !editing && (
              <span className="cv-heading-level">H{cat.heading_level}</span>
            )}
            {embeddingLabel && (
              <span className="cv-embedding-stats">{embeddingLabel}</span>
            )}
          </>
        }
        overflowActions={categoryHeaderActions}
      />

      {editing && cat && (
        <CategoryEditor
          cat={cat}
          onSave={handleSave}
          onCancel={() => setEditing(false)}
          onPrivacyChanged={handlePrivacyChanged}
        />
      )}

      {!editing && hiddenNoteCount > 0 && (
        <div className="cv-hidden-count" role="note">
          {hiddenNoteCount} note{hiddenNoteCount !== 1 ? 's' : ''} hidden by this category
          (open them from the Hidden notes view).
        </div>
      )}

      {!editing && notes.length === 0 && hiddenNoteCount === 0 ? (
        <div className="cv-empty">No notes in this category yet.</div>
      ) : !editing && notes.length > 0 ? (
        <div className="cv-list selectable" ref={attachScrollElement}>
          {notes.map((note) => (
            <div
              key={note.id}
              className="cv-card"
              onClick={() => openEditor(note.id)}
              role="button"
              tabIndex={0}
              onKeyDown={(e) => e.key === 'Enter' && openEditor(note.id)}
            >
              <div className="cv-card-header">
                <span className="cv-card-title">{displayTitle(note.title, note.summary, note.body)}</span>
                {note.pin_locked && <Icon name="lock" size={12} title="PIN-locked" />}
                <span className="cv-card-type">{note.type}</span>
              </div>
              {note.pin_locked ? (
                <p className="cv-card-summary">Locked — enter PIN to view</p>
              ) : (
                <>
                  {note.summary && <p className="cv-card-summary">{note.summary}</p>}
                  {note.body && (
                    <p className="cv-card-body">{note.body.slice(0, 180)}{note.body.length > 180 ? '…' : ''}</p>
                  )}
                </>
              )}
              <div className="cv-card-meta">
                <span className={note.sorted ? 'cv-status cv-status-done' : 'cv-status cv-status-pending'}>
                  <Icon name={note.sorted ? 'check_circle' : 'radio_button_unchecked'} size={13} />
                  {note.sorted ? 'Sorted' : 'Unsorted'}
                </span>
                <span className="cv-card-date">{new Date(note.metadata.dates.updated).toLocaleDateString()}</span>
              </div>
            </div>
          ))}
        </div>
      ) : null}
    </div>
  );
}
