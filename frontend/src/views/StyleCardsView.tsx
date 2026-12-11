// Style cards: capture writing style for LLM-driven rewrites and style grading.

import { useCallback, useEffect, useRef, useState } from 'react';
import { api } from '../lib/api';
import { requestConfirmation } from '../lib/confirmDialogStore';
import { useStore } from '../lib/store';
import { stashUnsavedStyleCardDraft, takeUnsavedStyleCardDraft } from '../lib/styleCardDraftStash';
import type { StyleCard, StyleVerbosity, StylePerspective, StyleReadingLevel, StyleVoice } from '../types';
import { Icon } from '../components/Icon';
import './StyleCardsView.css';
import { SidebarMenuButton } from '../components/PageHeader';

const VERBOSITIES: StyleVerbosity[] = ['succinct', 'standard', 'expansive'];
const PERSPECTIVES: StylePerspective[] = [
  'first_person_singular',
  'first_person_plural',
  'first_person_soliloquy',
  'second_person',
  'third_person_objective',
  'third_person_omniscient',
  'third_person_limited',
];
const READING_LEVELS: StyleReadingLevel[] = ['elementary', 'accessible', 'advanced', 'expert'];
const VOICES: StyleVoice[] = ['active', 'passive'];

function humanize(s: string): string {
  return s.replace(/_/g, ' ').replace(/\b\w/g, (c) => c.toUpperCase());
}

// ── Built-in card id sentinel ─────────────────────────────────────────────────

const isBuiltin = (id: string) => id.startsWith('builtin:');


// ── Blank card for new user cards ─────────────────────────────────────────────

const blankCard = (): StyleCard => ({
  id: '',
  version: 1,
  name: '',
  short_description: '',
  verbosity: 'standard',
  perspective: 'first_person_singular',
  reading_level: 'accessible',
  voice: 'active',
  patterns: [],
  exemplars: [],
  source_urls: [],
});

// ── Editor ────────────────────────────────────────────────────────────────────

interface CardEditorProps {
  initial: StyleCard;
  // Edits stashed when the view last unmounted mid-edit; they start out unsaved against `initial`.
  restoredDraft?: StyleCard;
  onSave: (card: StyleCard) => Promise<void>;
  onCancel: () => void;
  busy: boolean;
  onBusyChange: (busy: boolean) => void;
  onUnsavedChangesChange: (hasUnsavedChanges: boolean) => void;
  onDraftChange: (draft: StyleCard) => void;
}

function CardEditor({ initial, restoredDraft, onSave, onCancel, busy, onBusyChange, onUnsavedChangesChange, onDraftChange }: CardEditorProps) {
  const [card, setCard] = useState<StyleCard>(restoredDraft ?? initial);
  useEffect(() => { onDraftChange(card); }, [card, onDraftChange]);
  const [error, setError] = useState<string | null>(null);

  // The parent must know about unsaved edits before it switches cards, because switching
  // unmounts this editor and its draft is lost. Reporting false on unmount keeps a closed
  // editor from leaving a stale "dirty" flag behind.
  const hasUnsavedChanges = JSON.stringify(card) !== JSON.stringify(initial);
  useEffect(() => { onUnsavedChangesChange(hasUnsavedChanges); }, [hasUnsavedChanges, onUnsavedChangesChange]);
  useEffect(() => () => onUnsavedChangesChange(false), [onUnsavedChangesChange]);

  const patch = (partial: Partial<StyleCard>) => setCard((c) => ({ ...c, ...partial }));

  const addPattern = () => patch({ patterns: [...card.patterns, { text: '' }] });
  const updatePattern = (i: number, text: string) =>
    patch({ patterns: card.patterns.map((p, j) => (j === i ? { text } : p)) });
  const removePattern = (i: number) =>
    patch({ patterns: card.patterns.filter((_, j) => j !== i) });

  const addExemplar = () => patch({ exemplars: [...card.exemplars, { text: '' }] });
  const updateExemplar = (i: number, text: string) =>
    patch({ exemplars: card.exemplars.map((e, j) => (j === i ? { text } : e)) });
  const removeExemplar = (i: number) =>
    patch({ exemplars: card.exemplars.filter((_, j) => j !== i) });

  const submit = async () => {
    if (!card.name.trim()) { setError('Name is required.'); return; }
    onBusyChange(true);
    setError(null);
    try {
      const saved = await api.saveStyleCard(card);
      await onSave(saved);
    } catch (e) {
      setError(String(e));
    } finally {
      onBusyChange(false);
    }
  };

  return (
    <div className="sc-editor">
      <h3 className="sc-editor-title">{card.id ? 'Edit style card' : 'New style card'}</h3>
      {error && <div className="sc-error" onClick={() => setError(null)}>{error}</div>}

      <label className="sc-field">
        <span>Name</span>
        <input
          value={card.name}
          onChange={(e) => patch({ name: e.target.value })}
          placeholder="e.g., Shakespearean Narrator, TED Talk, Administrative Email"
        />
      </label>

      <label className="sc-field">
        <span>Short description</span>
        <textarea
          value={card.short_description}
          onChange={(e) => patch({ short_description: e.target.value })}
          rows={2}
          placeholder="Describe the overall tone (e.g., enthusiastic, cynical, objective) and vocabulary level."
        />
      </label>

      <div className="sc-attrs-grid">
        <label className="sc-field">
          <span>Verbosity</span>
          <select value={card.verbosity} onChange={(e) => patch({ verbosity: e.target.value as StyleVerbosity })}>
            {VERBOSITIES.map((v) => <option key={v} value={v}>{humanize(v)}</option>)}
          </select>
        </label>
        <label className="sc-field">
          <span>Perspective</span>
          <select value={card.perspective} onChange={(e) => patch({ perspective: e.target.value as StylePerspective })}>
            {PERSPECTIVES.map((p) => <option key={p} value={p}>{humanize(p)}</option>)}
          </select>
        </label>
        <label className="sc-field">
          <span>Reading level</span>
          <select value={card.reading_level} onChange={(e) => patch({ reading_level: e.target.value as StyleReadingLevel })}>
            {READING_LEVELS.map((r) => <option key={r} value={r}>{humanize(r)}</option>)}
          </select>
        </label>
        <label className="sc-field">
          <span>Voice</span>
          <select value={card.voice} onChange={(e) => patch({ voice: e.target.value as StyleVoice })}>
            {VOICES.map((v) => <option key={v} value={v}>{humanize(v)}</option>)}
          </select>
        </label>
      </div>

      <div className="sc-exemplars">
        <div className="sc-subhead">
          Patterns
          <button className="btn btn--sm" onClick={addPattern}>+ Add</button>
        </div>
        {card.patterns.map((p, i) => (
          <div key={i} className="sc-exemplar-row">
            <textarea
              className="sc-pattern-input"
              value={p.text}
              onChange={(e) => updatePattern(i, e.target.value)}
              rows={2}
              placeholder="Describe a recurring style element or anti-pattern…"
            />
            <button className="btn btn--ghost btn--icon btn--sm sc-remove-btn" onClick={() => removePattern(i)} title="Remove">×</button>
          </div>
        ))}
      </div>

      <div className="sc-exemplars">
        <div className="sc-subhead">
          Exemplars
          <button className="btn btn--sm" onClick={addExemplar}>+ Add</button>
        </div>
        {card.exemplars.map((ex, i) => (
          <div key={i} className="sc-exemplar-row">
            <textarea
              className="sc-pattern-input"
              value={ex.text}
              onChange={(e) => updateExemplar(i, e.target.value)}
              rows={2}
              placeholder="1–3 sentence snippet…"
            />
            <button className="btn btn--ghost btn--icon btn--sm sc-remove-btn" onClick={() => removeExemplar(i)} title="Remove">×</button>
          </div>
        ))}
      </div>

      <div className="sc-editor-actions">
        <button className="btn" onClick={onCancel} disabled={busy}>Cancel</button>
        <button className="btn btn--primary" onClick={submit} disabled={busy}>
          {busy ? 'Saving…' : 'Save'}
        </button>
      </div>
    </div>
  );
}

// ── Detail ────────────────────────────────────────────────────────────────────

function CardDetail({
  card,
  onEdit,
  onDelete,
  onDuplicate,
}: {
  card: StyleCard;
  onEdit?: () => void;
  onDelete?: () => void;
  onDuplicate?: () => void;
}) {
  const builtin = isBuiltin(card.id);
  return (
    <div className="sc-detail">
      <div className="sc-detail-header">
        <div className="sc-detail-header-top">
          <div className="sc-detail-title-row">
            <h2 className="sc-detail-name">{card.name}</h2>
            {builtin && <span className="sc-builtin-badge">Built-in</span>}
          </div>
          <div className="sc-detail-actions">
            {builtin ? (
              <button className="btn" onClick={onDuplicate}>Duplicate</button>
            ) : (
              <>
                <button className="btn" onClick={onEdit}>Edit</button>
                <button className="btn btn--danger" onClick={onDelete}>Delete</button>
              </>
            )}
          </div>
        </div>
        <p className="sc-detail-desc">{card.short_description}</p>
      </div>

      <div className="sc-attrs-grid sc-detail-attrs">
        {([
          ['Verbosity', card.verbosity],
          ['Perspective', card.perspective],
          ['Reading level', card.reading_level],
          ['Voice', card.voice],
        ] as [string, string][]).map(([label, value]) => (
          <div key={label} className="sc-attr">
            <span className="sc-attr-label">{label}</span>
            <span className="sc-attr-value">{humanize(value)}</span>
          </div>
        ))}
      </div>

      {card.patterns.length > 0 && (
        <div className="sc-exemplars-display">
          <div className="sc-subhead sc-subhead-plain">Patterns</div>
          <ul className="sc-patterns-list">
            {card.patterns.map((p, i) => (
              <li key={i} className="sc-pattern-item">{p.text}</li>
            ))}
          </ul>
        </div>
      )}

      {card.exemplars.length > 0 && (
        <div className="sc-exemplars-display">
          <div className="sc-subhead sc-subhead-plain">Exemplars</div>
          {card.exemplars.map((ex, i) => (
            <blockquote key={i} className="sc-exemplar-text">"{ex.text}"</blockquote>
          ))}
        </div>
      )}
    </div>
  );
}

// ── Root view ─────────────────────────────────────────────────────────────────

export function StyleCardsView() {
  const [cards, setCards] = useState<StyleCard[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [editing, setEditing] = useState<StyleCard | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  // Bumped on every open so each editing session gets a fresh CardEditor instance; without
  // this, React reuses the instance and its state keeps the previous card's id and draft.
  const [editorSessionKey, setEditorSessionKey] = useState(0);
  const [editorHasUnsavedChanges, setEditorHasUnsavedChanges] = useState(false);
  const [editorSaving, setEditorSaving] = useState(false);
  const [restoredDraft, setRestoredDraft] = useState<StyleCard | undefined>(undefined);
  const bookPath = useStore((s) => s.book?.path ?? null);
  // Read by the unmount cleanup, which must see the latest editor state, not the first render's.
  const editingRef = useRef<StyleCard | null>(null);
  const latestDraftRef = useRef<StyleCard | null>(null);
  const listItemRefs = useRef(new Map<string, HTMLButtonElement>());
  const newButtonRef = useRef<HTMLButtonElement>(null);
  const listRef = useRef<HTMLElement>(null);
  const listScrollTop = useRef(0);
  const listReturnCardId = useRef<string | null>(null);
  const detailBackButton = useRef<HTMLButtonElement>(null);
  useEffect(() => { editingRef.current = editing; }, [editing]);
  const handleDraftChange = useCallback((draft: StyleCard) => { latestDraftRef.current = draft; }, []);

  const openEditor = useCallback((card: StyleCard, draft?: StyleCard) => {
    latestDraftRef.current = draft ?? card;
    setRestoredDraft(draft);
    setEditorSessionKey((previousKey) => previousKey + 1);
    setEditing(card);
  }, []);

  useEffect(() => {
    if (!bookPath) return undefined;
    const stashed = takeUnsavedStyleCardDraft(bookPath);
    if (stashed) openEditor(stashed.editedCard, stashed.draft);
    return () => {
      const editedCard = editingRef.current;
      const draft = latestDraftRef.current;
      if (editedCard && draft && JSON.stringify(draft) !== JSON.stringify(editedCard)) {
        stashUnsavedStyleCardDraft({ bookPath, editedCard, draft });
      }
    };
  }, [bookPath, openEditor]);

  // Switching away from the editor discards its draft, so confirm first when there is one.
  const canLeaveEditorWithoutLosingChanges = async () =>
    !editorSaving && (!editorHasUnsavedChanges || requestConfirmation({
      message: 'Discard unsaved changes to this style card?',
      confirmLabel: 'Discard',
      destructive: true,
    }));

  const rememberListPosition = (cardId: string | null) => {
    listScrollTop.current = listRef.current?.scrollTop ?? 0;
    listReturnCardId.current = cardId;
    requestAnimationFrame(() => detailBackButton.current?.focus({ preventScroll: true }));
  };

  const restoreListPosition = useCallback(() => {
    requestAnimationFrame(() => {
      if (listRef.current) listRef.current.scrollTop = listScrollTop.current;
      const cardId = listReturnCardId.current;
      const cardButton = cardId ? listItemRefs.current.get(cardId) : undefined;
      (cardButton ?? newButtonRef.current)?.focus({ preventScroll: true });
    });
  }, []);

  const selectCard = async (id: string) => {
    if (!(await canLeaveEditorWithoutLosingChanges())) return;
    rememberListPosition(id);
    setSelected(id);
    setEditing(null);
  };

  const load = useCallback(async () => {
    try {
      setCards(await api.listStyleCards());
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => { load(); }, [load]);

  const handleSave = useCallback(async (saved: StyleCard) => {
    setCards((previous) => previous.some((card) => card.id === saved.id)
      ? previous.map((card) => card.id === saved.id ? saved : card)
      : [...previous, saved]);
    await load();
    setEditing(null);
    setSelected(saved.id);
  }, [load]);

  const handleDelete = useCallback(async (id: string) => {
    if (!(await requestConfirmation({ message: 'Delete this style card?', confirmLabel: 'Delete', destructive: true }))) return;
    try {
      await api.deleteStyleCard(id);
      setCards((prev) => prev.filter((c) => c.id !== id));
      if (selected === id) {
        setSelected(null);
        restoreListPosition();
      }
    } catch (e) {
      setError(String(e));
    }
  }, [restoreListPosition, selected]);

  const handleDuplicate = useCallback((card: StyleCard) => {
    const copy = { ...card, id: '', name: `${card.name} (copy)` };
    openEditor(copy);
    setSelected(null);
  }, [openEditor]);

  const returnToList = async () => {
    if (editing && !(await canLeaveEditorWithoutLosingChanges())) return;
    setEditing(null);
    setSelected(null);
    restoreListPosition();
  };

  const builtinCards = cards.filter((c) => isBuiltin(c.id));
  const userCards = cards.filter((c) => !isBuiltin(c.id));
  const selectedCard = cards.find((c) => c.id === selected) ?? null;

  if (loading) return <div className="sc-state">Loading style cards…</div>;

  return (
    <div className="sc-root" data-detail-open={Boolean(editing || selectedCard)}>
      {/* Left: card list */}
      <div className="sc-sidebar">
        <div className="sc-sidebar-header">
          <SidebarMenuButton />
          <h2 className="sc-sidebar-title">Style Cards</h2>
          <button
            ref={newButtonRef}
            className="btn btn--primary"
            onClick={async () => {
              if (!(await canLeaveEditorWithoutLosingChanges())) return;
              rememberListPosition(null);
              openEditor(blankCard());
              setSelected(null);
            }}
          >
            + New
          </button>
        </div>
        {error && <div className="sc-error" onClick={() => setError(null)}>{error}</div>}

        <nav className="sc-list" ref={listRef} aria-label="Style cards">
          {[
            { label: 'Built-in', entries: builtinCards },
            { label: 'Your cards', entries: userCards },
          ].map(({ label, entries }) => entries.length > 0 && (
            <section key={label}>
              <h3 className="sc-list-section-label">{label}</h3>
              {entries.map((card) => (
                <button
                  key={card.id}
                  ref={(element) => {
                    if (element) listItemRefs.current.set(card.id, element);
                    else listItemRefs.current.delete(card.id);
                  }}
                  className={`sc-list-item ${selected === card.id ? 'active' : ''}`}
                  aria-pressed={selected === card.id}
                  onClick={() => selectCard(card.id)}
                >
                  <div className="sc-list-item-title">{card.name || '(no name)'}</div>
                  <div className="sc-list-item-attrs">
                    {humanize(card.verbosity)} · {humanize(card.reading_level)}
                  </div>
                </button>
              ))}
            </section>
          ))}

          {userCards.length === 0 && (
            <div className="sc-empty">No custom cards yet. Create one or duplicate a built-in.</div>
          )}
        </nav>
      </div>

      {/* Right: editor or detail */}
      <div className="sc-main">
        {(editing || selectedCard) && (
          <div className="sc-detail-navigation">
            <SidebarMenuButton />
            <button ref={detailBackButton} className="btn btn--ghost sc-back-btn" type="button" onClick={returnToList} disabled={editorSaving}>
              <Icon name="arrow_back" size={18} /> Back to Style Cards
            </button>
          </div>
        )}
        {error && <div className="sc-error sc-detail-error" role="alert">{error}</div>}
        {editing ? (
          <CardEditor
            key={editorSessionKey}
            initial={editing}
            restoredDraft={restoredDraft}
            onSave={handleSave}
            onCancel={async () => {
              if (!(await canLeaveEditorWithoutLosingChanges())) return;
              setEditing(null);
              if (!selected) restoreListPosition();
            }}
            busy={editorSaving}
            onBusyChange={setEditorSaving}
            onUnsavedChangesChange={setEditorHasUnsavedChanges}
            onDraftChange={handleDraftChange}
          />
        ) : selectedCard ? (
          <CardDetail
            card={selectedCard}
            onEdit={() => openEditor(selectedCard)}
            onDelete={() => handleDelete(selectedCard.id)}
            onDuplicate={() => handleDuplicate(selectedCard)}
          />
        ) : (
          <div className="sc-placeholder">
            <p>Select a style card or create a new one.</p>
            <p className="sc-placeholder-hint">
              Style cards capture writing style attributes so the LLM can rewrite or grade notes in that style.
            </p>
          </div>
        )}
      </div>
    </div>
  );
}
