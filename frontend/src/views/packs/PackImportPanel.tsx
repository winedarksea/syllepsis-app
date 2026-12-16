// Bring in a pack: the file, where it goes, then what will change there. "Merge into this book"
// takes the notes reviewed below; "Create new book" always takes the whole pack and leaves this
// book alone. Both wait for writes still on their way to disk: a merge compares the pack with what
// is saved, and a new book replaces this one in the backend.

import { useState } from 'react';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { Icon } from '../../components/Icon';
import { SegmentedChoice } from '../../components/SegmentedChoice';
import { api } from '../../lib/api';
import { describeError } from '../../lib/describeError';
import { noteCountText } from '../../lib/noteCountText';
import { categoriesForPickers } from '../../lib/categoryVisibility';
import { awaitAllPendingBookWrites } from '../../lib/pendingBookWrites';
import { usePlatformBooksFolder } from '../../lib/platformBooksFolder';
import { useStore } from '../../lib/store';
import { useWorkspaceNoticeStore } from '../../workspaceNoticeStore';
import type { ImportPreview, NoteResolution } from '../../types';
import { PACK_FILE_FILTERS } from './packFile';
import { localEditConsequences, packImportPlan, packImportReportText } from './packImportPlan';
import { PackMergeReview } from './PackMergeReview';
import { scrollOutcomeIntoView } from './scrollOutcomeIntoView';

type ImportDestination = 'this_book' | 'new_book';

const IMPORT_DESTINATIONS = [
  { value: 'this_book', label: 'Merge into this book' },
  { value: 'new_book', label: 'Create new book' },
] as const satisfies readonly { value: ImportDestination; label: string }[];

const UNSAVED_NOTE_TEXT = 'A note in this book could not be saved, so nothing was imported.';

interface SelectedPack {
  path: string;
  preview: ImportPreview;
}

export function PackImportPanel() {
  const book = useStore((state) => state.book);
  const categories = useStore((state) => state.categories);
  const setBook = useStore((state) => state.setBook);
  const showWorkspaceNotice = useWorkspaceNoticeStore((state) => state.showWorkspaceNotice);
  const [pack, setPack] = useState<SelectedPack | null>(null);
  const [destination, setDestination] = useState<ImportDestination>('this_book');
  const [newBookName, setNewBookName] = useState('');
  const [leftOutNoteIds, setLeftOutNoteIds] = useState<ReadonlySet<string>>(new Set());
  const [categoryMap, setCategoryMap] = useState<Record<string, string>>({});
  const [resolutions, setResolutions] = useState<Record<string, NoteResolution>>({});
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [reportText, setReportText] = useState<string | null>(null);
  const platformBooksFolder = usePlatformBooksFolder(setError);

  /** Runs `work` once everything typed in this book is on disk; stays put when it is not. */
  const runWhenBookIsSaved = async (work: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    setReportText(null);
    try {
      if (!(await awaitAllPendingBookWrites())) {
        setError(UNSAVED_NOTE_TEXT);
        return;
      }
      await work();
    } catch (thrown) {
      setError(describeError(thrown).summary);
    } finally {
      setBusy(false);
    }
  };

  /** Shows `preview` with every choice about its notes back at its default. */
  const reviewPack = (path: string, preview: ImportPreview) => {
    setPack({ path, preview });
    setLeftOutNoteIds(new Set());
    setResolutions({});
    setCategoryMap(Object.fromEntries(
      preview.category_suggestions.flatMap((mapping) => mapping.suggested_local ? [[mapping.incoming, mapping.suggested_local]] : []),
    ));
  };

  const selectPack = (path: string, preview: ImportPreview) => {
    reviewPack(path, preview);
    setDestination(preview.manifest.export_kind === 'book' ? 'new_book' : 'this_book');
    setNewBookName(preview.manifest.name);
  };

  const choosePackFile = async () => {
    const picked = await openDialog({ multiple: false, title: 'Choose a pack file', filters: PACK_FILE_FILTERS });
    if (typeof picked !== 'string') return;
    await runWhenBookIsSaved(async () => selectPack(picked, await api.previewPack(picked)));
  };

  const choices = { leftOutNoteIds, resolutions };
  const plan = pack && packImportPlan(pack.preview, choices);

  const toggleNote = (noteId: string) => setLeftOutNoteIds((previous) => {
    const next = new Set(previous);
    if (!next.delete(noteId)) next.add(noteId);
    return next;
  });
  const changeCategoryMapping = (incoming: string, local: string) => setCategoryMap((previous) => {
    const next = { ...previous };
    if (local) next[incoming] = local; else delete next[incoming];
    return next;
  });

  const importIntoThisBook = () => runWhenBookIsSaved(async () => {
    if (!pack || !plan) return;
    const report = await api.importPack(pack.path, {
      selected_note_ids: plan.selectedNoteIds, category_map: categoryMap, resolutions,
    });
    setReportText(packImportReportText(report));
    // Compared again: the notes just added are no longer new. The import itself is done, so a
    // file that cannot be read again only closes the review.
    await api.previewPack(pack.path).then((preview) => reviewPack(pack.path, preview), () => setPack(null));
  });

  const createNewBook = async () => {
    // Until the platform answers (undefined) a phone, which has no folder picker, cannot be told
    // from a desktop; opening the picker on a phone would fail silently.
    if (!pack || platformBooksFolder === undefined) return;
    const parentFolder = platformBooksFolder ?? await openDialog({ directory: true, title: 'Choose folder for new book' });
    if (typeof parentFolder !== 'string') return;
    await runWhenBookIsSaved(async () => {
      const newBook = await api.importPackAsBook(pack.path, parentFolder, newBookName.trim());
      setBook(newBook);
      // setBook remounts the workspace and leaves this view, so what this panel would say is gone;
      // the workspace-level notice survives the swap and shows in the new book.
      showWorkspaceNotice(newBook.path, `Created book "${newBook.name}" from pack.`);
    });
  };

  const bookName = book?.name ?? 'this book';
  return (
    <section className="pack-panel" aria-label="Import a pack">
      {pack === null ? (
        <button type="button" className="btn pack-primary-action" disabled={busy} onClick={() => void choosePackFile()}>
          <Icon name="folder_open" size={18} />
          {busy ? 'Reading pack…' : 'Choose pack file…'}
        </button>
      ) : (
        <div className="pack-selected">
          <span className="pack-field__label">Selected pack</span>
          <div className="pack-selected__row">
            <span className="pack-selected__name">{pack.preview.manifest.name} · v{pack.preview.manifest.version}</span>
            <button type="button" className="btn btn--ghost" aria-label="Change pack file" disabled={busy} onClick={() => void choosePackFile()}>
              Change
            </button>
          </div>
          {pack.preview.manifest.description && <p className="pack-hint">{pack.preview.manifest.description}</p>}
        </div>
      )}

      {pack && plan && (
        <>
          <SegmentedChoice
            label="Destination"
            options={IMPORT_DESTINATIONS}
            value={destination}
            onChange={(next: ImportDestination) => { setDestination(next); setReportText(null); }}
            disabled={busy}
          />
          {destination === 'new_book' ? (
            <>
              <p className="pack-hint">
                The whole pack goes in: {noteCountText(pack.preview.notes.length)}. “{bookName}” is not changed, and the new book opens.
              </p>
              <label className="pack-field">
                <span className="pack-field__label">New book name</span>
                <input type="text" value={newBookName} onChange={(event) => setNewBookName(event.target.value)} />
              </label>
              <button
                type="button"
                className="btn btn--primary pack-primary-action"
                disabled={busy || platformBooksFolder === undefined || newBookName.trim() === ''}
                onClick={() => void createNewBook()}
              >
                {busy ? 'Creating…' : platformBooksFolder === null ? 'Create new book…' : 'Create new book'}
              </button>
            </>
          ) : (
            <>
              <p className="pack-hint">
                Adds the notes you keep below to “{bookName}”. To bring in the whole pack separately, choose Create new book.
              </p>
              <PackMergeReview
                plan={plan}
                choices={choices}
                onToggleNote={toggleNote}
                onResolutionChange={(noteId, resolution) => setResolutions((previous) => ({ ...previous, [noteId]: resolution }))}
                categorySuggestions={pack.preview.category_suggestions}
                categoryMap={categoryMap}
                onCategoryMappingChange={changeCategoryMapping}
                localCategories={categoriesForPickers(categories, Object.values(categoryMap)).map((category) => category.name)}
              />
              {plan.locallyEdited.length > 0 && (
                <p className="pack-hint" role="status">{localEditConsequences(plan, choices).join(' ')}</p>
              )}
              <button
                type="button"
                className="btn btn--primary pack-primary-action"
                disabled={busy || plan.selectedNoteIds.length === 0}
                onClick={() => void importIntoThisBook()}
              >
                {busy ? 'Importing…' : `Import ${noteCountText(plan.selectedNoteIds.length)} into ${bookName}`}
              </button>
            </>
          )}
        </>
      )}
      {reportText && <p ref={scrollOutcomeIntoView} className="pack-done" role="status"><Icon name="check" size={16} />{reportText}</p>}
      {error && <p ref={scrollOutcomeIntoView} className="pack-error" role="alert">{error}</p>}
    </section>
  );
}
