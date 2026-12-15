// Renders the sorted book as a continuous document (headings + paragraphs/bullets), windowed so
// only blocks near the viewport are mounted. Export buttons save the book as Markdown or HTML.

import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import { save as saveDialog, open as openDialog } from '@tauri-apps/plugin-dialog';
import { api } from '../lib/api';
import { useStore } from '../lib/store';
import { seedBookOrderFromBookView, useBookOrderStore } from '../lib/bookOrderStore';
import { currentBookChangeMarks, runDeferredRevalidation } from '../lib/bookChangeMarks';
import { peekHeldListView } from '../lib/heldListViewStore';
import { useHeldListView } from '../lib/useHeldListView';
import type { OverflowMenuEntry } from '../components/OverflowMenu';
import { DescribedErrorMessage } from '../components/DescribedErrorMessage';
import { describeError, type DescribedError } from '../lib/describeError';
import { showErrorToast, showToast } from '../lib/toastStore';
import { usePlatformBooksFolder } from '../lib/platformBooksFolder';
import { useBookCover } from '../lib/bookCoverStore';
import type { NoteDto, NoteScreenMode, PublishReport, RenderItem } from '../types';
import { groupRenderItemsIntoBlocks, type BookTocNote } from './book/bookBlocks';
import { BookToc } from './book/BookToc';
import { useBookWindowing } from './book/useBookWindowing';
import type { BookReadingAnchor } from './book/bookReadingPlaces';
import { useBookReadingPosition } from './book/useBookReadingPosition';
import { useBookScrollSpy } from './book/useBookScrollSpy';
import { BookViewEmptyState } from './book/BookViewEmptyState';
import { useMeasuredElementHeight } from './book/useMeasuredElementHeight';
import { WindowedBookDocument } from './book/WindowedBookDocument';
import { BookArrangePanel } from './book/BookArrangePanel';
import { BookViewHeader } from './book/BookViewHeader';
import { CompletionLog } from './book/CompletionLog';
import './BookView.css';

/** Book View has one instance per book, so one held-view key. */
const BOOK_VIEW_HELD_KEY = 'book';

/** Read the book, rearrange its notes, or list finished tasks. */
type BookViewMode = 'read' | 'arrange' | 'completion-log';
const BOOK_VIEW_MODE_TITLES: Record<Exclude<BookViewMode, 'read'>, string> = {
  arrange: 'Arrange',
  'completion-log': 'Completion log',
};

/** What Back from a note shows again: the document, at the place the reader left it. */
interface HeldBookView {
  items: RenderItem[];
  readingAnchor: BookReadingAnchor | null;
  expandedTocHeadingIds: ReadonlySet<string>;
}

/** Notes the editor saved, shown in the held document until the revalidation lands. */
function patchSavedNotesIntoRenderItems(items: RenderItem[], savedNotes: NoteDto[]): RenderItem[] {
  if (savedNotes.length === 0) return items;
  const latestById = new Map(savedNotes.map((note) => [note.id, note]));
  return items.map((item) => {
    if (item.kind !== 'note') return item;
    const saved = latestById.get(item.id);
    if (!saved || saved.pin_locked) return item;
    return { ...item, title: saved.title, summary: saved.summary, body: saved.body };
  });
}

// ── BookView ─────────────────────────────────────────────────────────────────

export function BookView() {
  const { openEditor, book, setActiveCategory, setView } = useStore();
  // Read once on mount; `useHeldListView` below holds the latest items again on unmount.
  const [heldAtMount] = useState(() => peekHeldListView<HeldBookView>(
    'book', BOOK_VIEW_HELD_KEY, useStore.getState().book?.path ?? null,
  ));
  const [items, setItems] = useState<RenderItem[]>(() => (
    heldAtMount ? patchSavedNotesIntoRenderItems(heldAtMount.state.items, heldAtMount.savedNotes) : []
  ));
  const [loading, setLoading] = useState(heldAtMount === null);
  const [error, setError] = useState<DescribedError | null>(null);
  const [exporting, setExporting] = useState(false);
  const [publishReport, setPublishReport] = useState<PublishReport | null>(null);
  const [publishNotice, setPublishNotice] = useState<string | null>(null);
  const [narrowTocOpen, setNarrowTocOpen] = useState(false);
  const [expandedTocHeadingIds, setExpandedTocHeadingIds] = useState<ReadonlySet<string>>(
    () => heldAtMount?.state.expandedTocHeadingIds ?? new Set(),
  );
  const [mode, setMode] = useState<BookViewMode>('read');
  // The narrow Contents drawer opens below the header and the publish/error banners, so it
  // never hides them; their height varies with how many rows the header tools wrap onto.
  const [attachTopChrome, topChromeHeightPx] = useMeasuredElementHeight();
  // Publishing writes a site into a chosen folder; phones have no folder picker.
  const folderPickerAvailable = usePlatformBooksFolder() === null;
  const cover = useBookCover(book?.book_id ?? null);

  const { blocks, tocEntries } = useMemo(() => groupRenderItemsIntoBlocks(items), [items]);
  const scrollerRef = useRef<HTMLDivElement>(null);
  // Also kept as state so the scroll spy starts once the scroller mounts after loading.
  const [scrollerElement, setScrollerElement] = useState<HTMLDivElement | null>(null);
  const documentRef = useRef<HTMLDivElement>(null);
  // Changes whenever an element above the document appears or goes, shifting where it starts.
  const layoutAboveDocumentKey = [mode, loading, blocks.length > 0, !!error, !!publishNotice, !!publishReport].join('|');
  const virtualizer = useBookWindowing(blocks, scrollerRef, documentRef, layoutAboveDocumentKey);
  const { scrollToBlock, scrollToNote, currentAnchor } = useBookReadingPosition({
    virtualizer, scroller: scrollerElement, blocks, reading: mode === 'read',
    initialAnchor: heldAtMount?.state.readingAnchor ?? null,
  });
  const currentHeadingId = useBookScrollSpy(virtualizer, scrollerElement, tocEntries);
  // Book View is for reading: a passage opens in Read, with Edit one click away in the editor.
  const openNoteForReading = useCallback(
    (id: string, mode: NoteScreenMode = 'read') => openEditor(id, mode),
    [openEditor],
  );
  const selectTocBlock = useCallback((blockIndex: number) => {
    scrollToBlock(blockIndex);
    setNarrowTocOpen(false);
  }, [scrollToBlock]);
  const selectTocNote = useCallback((tocNote: BookTocNote) => {
    scrollToNote(tocNote);
    setNarrowTocOpen(false);
  }, [scrollToNote]);
  const toggleTocChapter = useCallback((headingId: string) => {
    setExpandedTocHeadingIds((expanded) => {
      const next = new Set(expanded);
      if (!next.delete(headingId)) next.add(headingId);
      return next;
    });
  }, []);
  const openCategory = useCallback((category: string) => {
    setActiveCategory(category);
    setView('category');
  }, [setActiveCategory, setView]);

  const { attachScrollElement, recordShownStateFreshAsOf } = useHeldListView<HeldBookView>({
    view: 'book',
    key: BOOK_VIEW_HELD_KEY,
    snapshot: () => ({ items, readingAnchor: currentAnchor(), expandedTocHeadingIds }),
    ready: !loading && error === null,
  });

  // Back from the editor shows the held document at once (the full book is megabytes on a big
  // book): no refetch when nothing changed, else a revalidation once idle, cancelled if a note
  // is opened first.
  // Resolves with the items read, or null when the read failed (Arrange checks a move with it).
  const reloadBookView = useCallback(async (): Promise<RenderItem[] | null> => {
    const readAtStructureRevision = useBookOrderStore.getState().structureRevision;
    const bookPath = useStore.getState().book?.path ?? null;
    const marksAtStart = currentBookChangeMarks();
    try {
      const renderItems = await api.bookView();
      recordShownStateFreshAsOf(marksAtStart);
      setItems(renderItems);
      setError(null);
      if (bookPath !== null) seedBookOrderFromBookView(bookPath, renderItems, readAtStructureRevision);
      return renderItems;
    } catch (e) {
      setError(describeError(e));
      return null;
    } finally {
      setLoading(false);
    }
  }, [recordShownStateFreshAsOf]);

  // Arrange's Undo toast outlives the panel and Book View: reload only while Book View is open.
  const bookViewMountedRef = useRef(false);
  useEffect(() => {
    bookViewMountedRef.current = true;
    return () => { bookViewMountedRef.current = false; };
  }, []);
  const reloadBookViewIfOpen = useCallback(
    async (): Promise<RenderItem[] | null> => (bookViewMountedRef.current ? reloadBookView() : null),
    [reloadBookView],
  );

  useEffect(() => {
    const loadBookView = () => { void reloadBookView(); };
    if (!heldAtMount) {
      loadBookView();
      return undefined;
    }
    return heldAtMount.changed ? runDeferredRevalidation(loadBookView) : undefined;
  }, [heldAtMount, reloadBookView]);

  const attachScroller = useCallback((element: HTMLDivElement | null) => {
    scrollerRef.current = element;
    setScrollerElement(element);
    attachScrollElement(element);
  }, [attachScrollElement]);

  const exportMarkdown = useCallback(async () => {
    const path = await saveDialog({
      title: 'Export book as Markdown',
      defaultPath: `${book?.name ?? 'book'}.md`,
      filters: [{ name: 'Markdown', extensions: ['md'] }],
    });
    if (!path || typeof path !== 'string') return;
    setExporting(true);
    try {
      await api.exportMarkdownToFile(path);
      showToast({ kind: 'success', message: `Exported Markdown to ${path}` });
    } catch (e) { showErrorToast(e, 'Markdown export failed'); }
    finally { setExporting(false); }
  }, [book]);

  const exportHtml = useCallback(async () => {
    const path = await saveDialog({
      title: 'Export book as HTML',
      defaultPath: `${book?.name ?? 'book'}.html`,
      filters: [{ name: 'HTML', extensions: ['html', 'htm'] }],
    });
    if (!path || typeof path !== 'string') return;
    setExporting(true);
    try {
      await api.exportHtml(path);
      showToast({ kind: 'success', message: `Exported HTML to ${path}` });
    } catch (e) { showErrorToast(e, 'HTML export failed'); }
    finally { setExporting(false); }
  }, [book]);

  const publish = useCallback(async () => {
    const dir = await openDialog({ directory: true, multiple: false, title: 'Choose output folder for the published site' });
    if (!dir || typeof dir !== 'string') return;
    setExporting(true);
    setError(null);
    try {
      const report = await api.publishSite(dir);
      setPublishReport(report);
      setPublishNotice(
        `Published ${report.published_notes} note${report.published_notes !== 1 ? 's' : ''}` +
        `${report.excluded_private > 0 ? ` · ${report.excluded_private} withheld` : ''}` +
        `${report.missing_assets.length > 0 ? ` · ${report.missing_assets.length} missing asset${report.missing_assets.length !== 1 ? 's' : ''}` : ''}` +
        ` → ${report.index_path}`,
      );
    } catch (e) { setError(describeError(e)); }
    finally { setExporting(false); }
  }, []);

  const bookHeaderActions: OverflowMenuEntry[] = [
    { key: 'export-markdown', label: 'Export Markdown', onSelect: exportMarkdown, disabled: exporting },
    { key: 'export-html', label: 'Export HTML', onSelect: exportHtml, disabled: exporting },
    ...(folderPickerAvailable
      ? [{ key: 'publish', label: 'Publish…', onSelect: publish, disabled: exporting }]
      : []),
    { key: 'completion-log', label: 'Completion log', onSelect: () => setMode('completion-log') },
  ];

  if (loading) return <div className="bv-state">Loading book…</div>;
  if (error && items.length === 0) return <DescribedErrorMessage className="bv-state bv-error" error={error} />;
  if (items.length === 0) return <BookViewEmptyState />;

  return (
    <div
      className="bv-root selectable"
      ref={attachScroller}
      style={topChromeHeightPx === null ? undefined : { '--bv-narrow-toc-offset': `${topChromeHeightPx}px` } as CSSProperties}
    >
      <div className="bv-top-chrome" ref={attachTopChrome}>
        <BookViewHeader
          title={mode === 'read' ? book?.name ?? 'Book' : BOOK_VIEW_MODE_TITLES[mode]}
          icon={cover ? <span className="bv-cover-icon" aria-hidden="true">{cover}</span> : undefined}
          reading={mode === 'read'}
          hasContents={tocEntries.length > 0}
          contentsOpen={narrowTocOpen}
          onToggleContents={() => setNarrowTocOpen((open) => !open)}
          onArrange={() => setMode('arrange')}
          onDone={() => setMode('read')}
          actions={bookHeaderActions}
        />

        {error && (
          <div className="bv-publish-error" onClick={() => setError(null)} title="Click to dismiss">
            <DescribedErrorMessage error={error} />
          </div>
        )}

        {publishNotice && (
          <div className="bv-publish-notice">
            <span>{publishNotice}</span>
            {publishReport && publishReport.excluded_private > 0 && (
              <button className="bv-publish-link" onClick={() => setView('privacy')}>
                Why were notes withheld?
              </button>
            )}
            <button className="bv-publish-link" onClick={() => { setPublishNotice(null); setPublishReport(null); }}>
              Dismiss
            </button>
          </div>
        )}
      </div>

      {publishReport && (
        <section className="bv-publish-report">
          <p className="bv-publish-report-line">
            {publishReport.pages_written.length} page{publishReport.pages_written.length !== 1 ? 's' : ''} written to {publishReport.index_path}.
          </p>
          {publishReport.withheld_notes.length > 0 && (
            <div className="bv-publish-withheld">
              <span className="bv-publish-withheld-label">Withheld ({publishReport.withheld_notes.length}):</span>
              {publishReport.withheld_notes.map((n) => (
                <button key={n.id} className="bv-publish-note" onClick={() => openEditor(n.id)}>{n.title || '(untitled)'}</button>
              ))}
            </div>
          )}
          {publishReport.stale_removed.length > 0 && (
            <p className="bv-publish-report-line">
              Removed {publishReport.stale_removed.length} stale file{publishReport.stale_removed.length !== 1 ? 's' : ''}: {publishReport.stale_removed.join(', ')}
            </p>
          )}
          {publishReport.missing_assets.length > 0 && (
            <p className="bv-publish-report-line bv-publish-missing-assets">
              {publishReport.missing_assets.length} referenced asset{publishReport.missing_assets.length !== 1 ? 's are' : ' is'} missing
              or unreadable and will not display on the site: {publishReport.missing_assets.join(', ')}
            </p>
          )}
        </section>
      )}

      {mode === 'arrange' && <BookArrangePanel items={items} reloadBookView={reloadBookViewIfOpen} />}
      {mode === 'completion-log' && <CompletionLog onOpenNote={openNoteForReading} />}
      {mode === 'read' && (
        <p className="bv-touch-hint">Tap a passage to open its note. Press and hold to select text.</p>
      )}
      {mode === 'read' && <div className="bv-body">
        <WindowedBookDocument
          blocks={blocks}
          virtualizer={virtualizer}
          documentRef={documentRef}
          onOpenNote={openNoteForReading}
          onOpenCategory={openCategory}
        />
        {tocEntries.length > 0 && (
          <BookToc
            entries={tocEntries}
            currentHeadingId={currentHeadingId}
            narrowOpen={narrowTocOpen}
            expandedHeadingIds={expandedTocHeadingIds}
            onToggleChapter={toggleTocChapter}
            onSelectBlock={selectTocBlock}
            onSelectNote={selectTocNote}
          />
        )}
      </div>}
    </div>
  );
}
