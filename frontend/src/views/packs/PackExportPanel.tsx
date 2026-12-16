// Save a pack: what goes in first, then its name, then a summary counted by the exporter itself,
// so what will leave the book is on screen before a file is written.

import { useState } from 'react';
import { save as saveDialog } from '@tauri-apps/plugin-dialog';
import { Icon } from '../../components/Icon';
import { SegmentedChoice } from '../../components/SegmentedChoice';
import { SwitchRow } from '../../components/SwitchRow';
import { DisclosureRow, ValueSelectRow } from '../../components/ValueRow';
import { api } from '../../lib/api';
import { requestConfirmation } from '../../lib/confirmDialogStore';
import { describeError } from '../../lib/describeError';
import { awaitAllPendingBookWrites } from '../../lib/pendingBookWrites';
import { isPinRequiredError, usePinLockStore } from '../../lib/pinLock';
import { useStore } from '../../lib/store';
import type { ExportSpec, LockedNoteHandling } from '../../types';
import { PACK_FILE_EXTENSION, PACK_FILE_FILTERS } from './packFile';
import { packIdProblem, readSavedPacks, rememberSavedPack, suggestPackIdentity } from './packIdentity';
import { packExclusionsText, packSizeText, readableCopiesConfirmation, readableCopiesWarning } from './packExportSummary';
import { scrollOutcomeIntoView } from './scrollOutcomeIntoView';
import { usePackExportPreview } from './usePackExportPreview';

type ExportScope = 'categories' | 'whole_book';

const EXPORT_SCOPES = [
  { value: 'categories', label: 'Categories' },
  { value: 'whole_book', label: 'Whole book' },
] as const satisfies readonly { value: ExportScope; label: string }[];

const NO_CATEGORIES_CHOSEN_TEXT = 'Choose at least one category.';

/** `shown` false: the panel keeps its choices but asks core for nothing. */
export function PackExportPanel({ shown }: { shown: boolean }) {
  const book = useStore((state) => state.book);
  const categories = useStore((state) => state.categories);
  const requestUnlock = usePinLockStore((state) => state.requestUnlock);
  const bookId = book?.book_id ?? null;
  const [savedPacks, setSavedPacks] = useState(() => readSavedPacks(bookId));
  // The pack last saved from this book is the likeliest to be saved again, as its next version.
  const [lastSavedPack] = useState(() => savedPacks[0] ?? null);

  const [scope, setScope] = useState<ExportScope>(lastSavedPack?.wholeBook ? 'whole_book' : 'categories');
  const [chosenCategories, setChosenCategories] = useState<ReadonlySet<string>>(new Set(lastSavedPack?.categories));
  const [categoriesOpen, setCategoriesOpen] = useState(lastSavedPack === null);
  const [includeCommentary, setIncludeCommentary] = useState(false);
  const [lockedHandling, setLockedHandling] = useState<LockedNoteHandling>('skip');
  const [name, setName] = useState(lastSavedPack?.name ?? book?.name ?? '');
  const [description, setDescription] = useState(lastSavedPack?.description ?? '');
  /** Null until edited: the suggestion follows the name. */
  const [editedId, setEditedId] = useState<string | null>(null);
  const [editedVersion, setEditedVersion] = useState<string | null>(null);
  const [identityOpen, setIdentityOpen] = useState(false);
  const [saving, setSaving] = useState(false);
  const [outcome, setOutcome] = useState<{ kind: 'saved' | 'failed'; message: string } | null>(null);

  const wholeBook = scope === 'whole_book';
  // Only categories the book still has: a remembered one may have been removed since.
  const categoryNames = categories.map((category) => category.name).filter((category) => chosenCategories.has(category));
  const suggestedIdentity = suggestPackIdentity(name, savedPacks);
  const packId = editedId ?? suggestedIdentity.id;
  const version = editedVersion ?? suggestedIdentity.version;
  const nothingChosen = !wholeBook && categoryNames.length === 0;

  const contents: Pick<ExportSpec, 'categories' | 'note_ids' | 'export_all' | 'include_commentary' | 'locked_note_handling'> = {
    categories: wholeBook ? [] : categoryNames,
    note_ids: [],
    export_all: wholeBook,
    include_commentary: includeCommentary,
    locked_note_handling: lockedHandling,
  };
  const { preview, current: previewIsCurrent, error: previewError } = usePackExportPreview(
    nothingChosen ? null : { id: '', name: '', version: '', description: '', ...contents },
    shown && !saving,
  );
  const lockedNotes = preview?.locked_notes ?? 0;

  // Readable copies are agreed to for the notes then in view, so another choice starts from Skip.
  const changeScope = (change: () => void) => {
    change();
    setLockedHandling('skip');
    setOutcome(null);
  };
  const toggleCategory = (category: string) => changeScope(() => setChosenCategories((previous) => {
    const next = new Set(previous);
    if (!next.delete(category)) next.add(category);
    return next;
  }));

  const blockedReason = nothingChosen ? NO_CATEGORIES_CHOSEN_TEXT
    : preview && previewIsCurrent && preview.notes === 0 ? 'Nothing in this choice can be exported.'
      : name.trim() === '' ? 'Enter a pack name.'
        : packIdProblem(packId) ?? (version.trim() === '' ? 'Enter a version.' : null);
  const canSave = blockedReason === null && previewIsCurrent && preview !== null && !saving;

  /** Asks for the PIN at most once: a second failure is a real one. Null when the writer declined. */
  const exportUnlockingOnce = async (spec: ExportSpec, path: string) => {
    try {
      return await api.exportPack(spec, path);
    } catch (error) {
      if (!isPinRequiredError(error)) throw error;
      return await requestUnlock() ? api.exportPack(spec, path) : null;
    }
  };

  const savePack = async () => {
    if (!canSave) return;
    const spec: ExportSpec = { id: packId.trim(), name: name.trim(), version: version.trim(), description, ...contents };
    setSaving(true);
    setOutcome(null);
    try {
      if (lockedHandling === 'decrypt' && lockedNotes > 0 && !(await requestConfirmation({
        message: readableCopiesConfirmation(lockedNotes, includeCommentary), confirmLabel: 'Include readable copies', destructive: true,
      }))) return;
      if (!(await awaitAllPendingBookWrites())) {
        setOutcome({ kind: 'failed', message: 'A note could not be saved, so the pack was not made.' });
        return;
      }
      const path = await saveDialog({
        title: 'Save pack', defaultPath: `${spec.id}${PACK_FILE_EXTENSION}`, filters: PACK_FILE_FILTERS,
      });
      if (!path) return;
      const result = await exportUnlockingOnce(spec, path);
      if (result === null) return;
      if (bookId !== null) {
        rememberSavedPack(bookId, {
          id: spec.id, name: spec.name, version: spec.version, description, wholeBook, categories: categoryNames,
        });
        setSavedPacks(readSavedPacks(bookId));
      }
      // The form now offers this pack's next version.
      setEditedId(null);
      setEditedVersion(null);
      setLockedHandling('skip');
      const skipped = result.skippedLockedNotes;
      setOutcome({
        kind: 'saved',
        message: `Saved “${result.manifest.name}” ${result.manifest.version}.`
          + (skipped > 0 ? ` Skipped ${skipped} locked note${skipped === 1 ? '' : 's'}.` : ''),
      });
    } catch (error) {
      setOutcome({ kind: 'failed', message: describeError(error).summary });
    } finally {
      setSaving(false);
    }
  };

  return (
    <section className="pack-panel" aria-label="Export a pack">
      <SegmentedChoice
        label="Include"
        options={EXPORT_SCOPES}
        value={scope}
        onChange={(next: ExportScope) => changeScope(() => setScope(next))}
      />

      <div className="value-rows">
        {!wholeBook && (
          <DisclosureRow
            label="Categories"
            value={categoryNames.length > 0 ? categoryNames.map((category) => `#${category}`).join(', ') : 'None chosen'}
            open={categoriesOpen}
            onToggle={() => setCategoriesOpen((open) => !open)}
          >
            {categories.length === 0 && <p className="pack-hint">No categories in this book yet.</p>}
            {/* Exporting is deliberate, so hidden categories are listed too, marked, rather than
                forcing an un-hide first (user decision, 2026-12-10). */}
            {categories.map((category) => (
              <label key={category.name} className="pack-check-row">
                <input
                  type="checkbox"
                  checked={chosenCategories.has(category.name)}
                  onChange={() => toggleCategory(category.name)}
                />
                <span>#{category.name}{category.hidden_in_lists && <span className="pack-check-row__note"> (hidden)</span>}</span>
              </label>
            ))}
          </DisclosureRow>
        )}
        <SwitchRow
          label="Include commentary"
          description="Proposals, notes and footnotes attached to these notes."
          checked={includeCommentary}
          onChange={(checked) => { setIncludeCommentary(checked); setOutcome(null); }}
        />
        <ValueSelectRow
          label="PIN-locked notes"
          value={lockedHandling}
          disabled={lockedNotes === 0}
          onChange={(handling: LockedNoteHandling) => { setLockedHandling(handling); setOutcome(null); }}
          options={lockedNotes === 0
            ? [{ value: 'skip', label: 'None' }]
            : [
              { value: 'skip', label: `Skip ${lockedNotes}` },
              { value: 'decrypt', label: lockedNotes === 1 ? 'Include a readable copy' : `Include ${lockedNotes} readable copies` },
            ]}
          description={lockedHandling === 'decrypt'
            ? <span className="pack-warning">{readableCopiesWarning(lockedNotes)}</span>
            : undefined}
        />
      </div>

      <label className="pack-field">
        <span className="pack-field__label">Pack name</span>
        <input type="text" value={name} onChange={(event) => { setName(event.target.value); setOutcome(null); }} />
      </label>
      <div className="value-rows">
        <DisclosureRow
          label="ID and version"
          value={`${packId} · ${version}`}
          open={identityOpen}
          onToggle={() => setIdentityOpen((open) => !open)}
        >
          <p className="pack-hint">
            Readers’ books recognize a new version by its ID. Keep the ID, and raise the version each time.
          </p>
          <div className="pack-identity-fields">
            <label className="pack-field">
              <span className="pack-field__label">Pack ID</span>
              <input type="text" value={packId} autoCapitalize="none" spellCheck={false} onChange={(event) => setEditedId(event.target.value)} />
            </label>
            <label className="pack-field">
              <span className="pack-field__label">Version</span>
              <input type="text" value={version} autoCapitalize="none" spellCheck={false} onChange={(event) => setEditedVersion(event.target.value)} />
            </label>
          </div>
          <label className="pack-field">
            <span className="pack-field__label">Description (optional)</span>
            <textarea rows={2} value={description} onChange={(event) => setDescription(event.target.value)} />
          </label>
        </DisclosureRow>
      </div>

      <div className="pack-summary" aria-live="polite" aria-busy={!nothingChosen && !previewIsCurrent}>
        <h3 className="pack-summary__label">Export summary</h3>
        {preview && !nothingChosen && (
          <div data-out-of-date={!previewIsCurrent}>
            <p className="pack-summary__size">{packSizeText(preview)}</p>
            <p className="pack-summary__detail">{packExclusionsText(preview, lockedHandling, includeCommentary)}</p>
            {lockedHandling === 'decrypt' && lockedNotes > 0 && (
              <p className="pack-warning">Includes {lockedNotes} locked {lockedNotes === 1 ? 'note' : 'notes'} in readable form.</p>
            )}
          </div>
        )}
        {blockedReason && <p className="pack-summary__detail">{blockedReason}</p>}
      </div>
      {previewError && <p className="pack-error" role="alert">Could not count the notes: {previewError}</p>}
      <button type="button" className="btn btn--primary pack-primary-action" disabled={!canSave} onClick={() => void savePack()}>
        {saving ? 'Saving…' : 'Save pack…'}
      </button>
      {outcome && (
        <p ref={scrollOutcomeIntoView} className={outcome.kind === 'saved' ? 'pack-done' : 'pack-error'} role={outcome.kind === 'saved' ? 'status' : 'alert'}>
          {outcome.kind === 'saved' && <Icon name="check" size={16} />}{outcome.message}
        </p>
      )}
    </section>
  );
}
