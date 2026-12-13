// Main workspace for an open book: sidebar, view switch, per-book lifecycle (PIN status,
// plugin languages, sidebar refresh). App mounts it keyed by book path, so a book swap
// remounts every per-book component.

import { useCallback, useEffect, useRef, useState } from 'react';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { useStore, type View } from './lib/store';
import { api } from './lib/api';
import { Sidebar } from './components/Sidebar';
import { BookView } from './views/BookView';
import { UnsortedQueue } from './views/UnsortedQueue';
import { CategoryView } from './views/CategoryView';
import { SearchView } from './views/SearchView';
import { GraphView } from './views/GraphView';
import { WorldView } from './views/WorldView';
import { PrivacyView } from './views/PrivacyView';
import { TrashView } from './views/TrashView';
import { PacksView } from './views/PacksView';
import { TextImportView } from './views/text-import/TextImportView';
import { Diagnostics } from './views/Diagnostics';
import { DuplicateReview } from './views/duplicates/DuplicateReview';
import { StatsView } from './views/StatsView';
import { StyleCardsView } from './views/StyleCardsView';
import { SettingsView } from './views/SettingsView';
import { Editor, type EditorBookSwitchHandle } from './editor/Editor';
import { Icon } from './components/Icon';
import { LlmJobTray } from './components/LlmJobTray';
import { UnlockPinModal } from './components/UnlockPinModal';
import { MassDeletionDialog } from './components/MassDeletionDialog';
import { PlaceInBookDialogHost } from './placement/PlaceInBookDialogHost';
import { UnsavedEditNotice } from './editor/unsavedEditRecovery';
import { WorkspaceNoticeBanner } from './WorkspaceNoticeBanner';
import { DismissibleErrorBanner, NoteLoadIssuesBanner } from './workspaceBanners';
import { CloudReconnectNoticeBanner } from './CloudReconnectNoticeBanner';
import { usePinLockStore, startPinLockListener } from './lib/pinLock';
import { useConfirmDialogStore } from './lib/confirmDialogStore';
import { useNotesChangedExternally } from './lib/useNotesChangedExternally';
import { useRememberLastBookView } from './lib/useRememberLastBookView';
import { useGitExclusionRefreshFailed } from './lib/useGitExclusionRefreshFailed';
import { refreshSidebarSummary, shouldRefreshSidebarOnViewChange } from './lib/sidebarRefresh';
import { noteStructureMayHaveChanged } from './lib/bookOrderStore';
import {
  bookChangedSince, currentBookChangeMarks, runDeferredRevalidation, type BookChangeMarks,
} from './lib/bookChangeMarks';
import { dropHeldListView, useHeldListViewStore } from './lib/heldListViewStore';
import { recordBackendNoteChange } from './lib/ipcWriteRevision';
import { listen } from '@tauri-apps/api/event';
import {
  createDrawingAndOpenEditor, createNoteAndOpenEditor, importImageAndOpenEditor,
} from './lib/createNoteAndOpenEditor';
import { APP_SHORTCUTS, useAppShortcut } from './lib/appShortcuts';

/** Mirrors syllepsis_tauri::commands::llm::queued_jobs::NOTE_UPDATED_EVENT (see Editor). */
const NOTE_UPDATED_EVENT = 'note-updated';
import type { ClassificationKind, ObjectType } from './types';

const DESKTOP_SIDEBAR_QUERY = '(width > 900px)';

const SEARCH_QUERY_INPUT_SELECTOR = '.search-input';

/** Cmd/Ctrl+K: SearchView focuses its query on mount; when it is already showing, focus it here. */
function openSearchViewAndFocusQuery() {
  const { view, setView } = useStore.getState();
  if (view !== 'search') {
    setView('search');
    return;
  }
  const queryInput = document.querySelector<HTMLInputElement>(SEARCH_QUERY_INPUT_SELECTOR);
  queryInput?.focus();
  queryInput?.select();
}

function readDesktopSidebarShell(): boolean {
  return typeof window !== 'undefined' && window.matchMedia
    ? window.matchMedia(DESKTOP_SIDEBAR_QUERY).matches
    : true;
}

export function Workspace() {
  const { view, editingNoteId, editingMode, setPluginRenderLanguages, setPluginsLoaded } = useStore();
  const mobileSidebarOpen = useStore((s) => s.sidebarOpen);
  const setMobileSidebarOpen = useStore((s) => s.setSidebarOpen);
  const desktopSidebarCollapsed = useStore((s) => s.desktopSidebarCollapsed);
  const setDesktopSidebarCollapsed = useStore((s) => s.setDesktopSidebarCollapsed);
  const [desktopSidebarShell, setDesktopSidebarShell] = useState(readDesktopSidebarShell);
  const desktopSidebarHidden = desktopSidebarShell && desktopSidebarCollapsed;
  const workspaceClassName = [
    'workspace',
    mobileSidebarOpen ? 'mobile-sidebar-open' : '',
    desktopSidebarHidden ? 'desktop-sidebar-collapsed' : '',
  ].filter(Boolean).join(' ');

  // PIN-lock session status: fetch once on open, then stay current via the shared listener
  // (unlocks/locks/idle-relock from any command land here). The status store outlives the
  // workspace, so clear the previous book's status first: `refresh` keeps the old value on error.
  // On close, cancel any pending unlock prompt so it cannot unlock the next book.
  const refreshPinLock = usePinLockStore((s) => s.refresh);
  useEffect(() => {
    usePinLockStore.setState({ status: null });
    startPinLockListener();
    refreshPinLock();
    return () => {
      if (usePinLockStore.getState().modalOpen) usePinLockStore.getState().resolveModal(false);
    };
  }, [refreshPinLock]);

  // A confirmation raised in this book (delete note, delete category, ...) must not be answered
  // after the book closed: accepting it then would act on whatever is open next.
  useEffect(() => () => useConfirmDialogStore.getState().cancelAllPendingRequests(), []);

  // Refresh sidebar data on view change, mainly when returning from the editor
  // (rules in shouldRefreshSidebarOnViewChange).
  const previousViewRef = useRef<View | null>(null);
  // Marks taken on entering the editor: leaving it refreshes the sidebar only if something that
  // could change it happened meanwhile, and then once idle rather than on the way back.
  const marksAtEditorEntryRef = useRef<BookChangeMarks | null>(null);
  const cancelDeferredSidebarRefreshRef = useRef<(() => void) | null>(null);
  useEffect(() => {
    const previousView = previousViewRef.current;
    previousViewRef.current = view;
    if (view === 'editor') {
      const sidebarRefreshWasPending = cancelDeferredSidebarRefreshRef.current !== null;
      cancelDeferredSidebarRefreshRef.current?.();
      cancelDeferredSidebarRefreshRef.current = null;
      // A refresh cancelled before it ran leaves the sidebar stale as of the earlier marks: keep
      // them, or the next return would see "no change" and never refresh.
      if (previousView !== 'editor' && !(sidebarRefreshWasPending && marksAtEditorEntryRef.current)) {
        marksAtEditorEntryRef.current = currentBookChangeMarks();
      }
      return;
    }
    // Only the list view the editor was opened from is held; any other destination drops it.
    if (useHeldListViewStore.getState().held?.view !== view) dropHeldListView();
    if (previousView === 'editor') {
      const marksAtEntry = marksAtEditorEntryRef.current;
      if (marksAtEntry && !bookChangedSince(marksAtEntry)) return;
      cancelDeferredSidebarRefreshRef.current = runDeferredRevalidation(() => {
        cancelDeferredSidebarRefreshRef.current = null;
        refreshSidebarSummary();
      });
      return;
    }
    if (shouldRefreshSidebarOnViewChange(previousView, view)) {
      refreshSidebarSummary();
      // A view that may have written (placed, merged, trashed, restored, imported notes) may have
      // changed the book order. The editor reports its own order-changing saves.
      noteStructureMayHaveChanged();
    }
  }, [view]);
  useEffect(() => () => cancelDeferredSidebarRefreshRef.current?.(), []);

  // An import, create or sync pass saved, but the git exclusion did not follow: say so.
  useGitExclusionRefreshFailed();
  // The book reopens on the view it was last left on.
  useRememberLastBookView();

  // Another program (an external editor, a sync pull) changed the book's files: refresh the
  // sidebar and remount the list views so they refetch. Views holding user input in progress
  // (search, import, settings) and the on-demand diagnostics pass are left alone; the editor
  // handles its own note (see Editor).
  const [externalChangeRevision, setExternalChangeRevision] = useState(0);
  useNotesChangedExternally(() => {
    setExternalChangeRevision((revision) => revision + 1);
    noteStructureMayHaveChanged();
    refreshSidebarSummary();
  });

  // A backend job (an applied AI result) rewrote a note: a list held across the editor visit
  // must revalidate on return, as after an editor save.
  useEffect(() => {
    let stopListening: (() => void) | null = null;
    let unmounted = false;
    listen(NOTE_UPDATED_EVENT, () => {
      recordBackendNoteChange();
      // An applied result can add categories, which can move the note in the book.
      noteStructureMayHaveChanged();
    })
      .then((unlisten) => { if (unmounted) unlisten(); else stopListening = unlisten; })
      // No Tauri runtime (tests, plain browser): there are no backend jobs to hear from.
      .catch(() => {});
    return () => {
      unmounted = true;
      stopListening?.();
    };
  }, []);

  useEffect(() => {
    if (!mobileSidebarOpen) return;
    const handleEscape = (event: KeyboardEvent) => {
      if (event.key === 'Escape') setMobileSidebarOpen(false);
    };
    window.addEventListener('keydown', handleEscape);
    return () => window.removeEventListener('keydown', handleEscape);
  }, [mobileSidebarOpen, setMobileSidebarOpen]);

  useEffect(() => {
    if (typeof window === 'undefined' || !window.matchMedia) return;
    const mediaQuery = window.matchMedia(DESKTOP_SIDEBAR_QUERY);
    const handleChange = () => setDesktopSidebarShell(mediaQuery.matches);
    handleChange();
    mediaQuery.addEventListener('change', handleChange);
    return () => mediaQuery.removeEventListener('change', handleChange);
  }, []);

  // Load the set of code languages that render plugins claim (once per workspace).
  // setPluginsLoaded(true) on both success and error so the editor never waits forever.
  useEffect(() => {
    api
      .listPlugins()
      .then((plugins) => {
        const languages = plugins
          .filter((p) => p.kind === 'code_block_renderer')
          .flatMap((p) => p.languages.map((l) => l.toLowerCase()));
        setPluginRenderLanguages([...new Set(languages)]);
      })
      .catch(console.error)
      .finally(() => setPluginsLoaded(true));
  }, [setPluginRenderLanguages, setPluginsLoaded]);

  const [workspaceActionError, setWorkspaceActionError] = useState<string | null>(null);
  const [switchingBook, setSwitchingBook] = useState(false);
  const editorBookSwitch = useRef<EditorBookSwitchHandle>(null);
  const switchInProgress = useRef(false);

  const handleSwitchBook = useCallback(async () => {
    if (switchInProgress.current) return;
    const { book, view, editingNoteId, closeBook } = useStore.getState();
    if (view === 'editor' && editingNoteId) {
      const editor = editorBookSwitch.current;
      if (!editor) return;
      switchInProgress.current = true;
      setSwitchingBook(true);
      try {
        const saved = await editor.saveBeforeSwitch();
        if (editorBookSwitch.current !== editor) return;
        if (!saved) {
          setMobileSidebarOpen(false);
          return;
        }
      } finally {
        switchInProgress.current = false;
        setSwitchingBook(false);
      }
    }
    if (useStore.getState().book !== book) return;
    setMobileSidebarOpen(false);
    closeBook();
  }, [setMobileSidebarOpen]);

  const handleNewNote = useCallback(async (type: ObjectType = 'note', classification?: ClassificationKind) => {
    try {
      await createNoteAndOpenEditor(type, { classification });
    } catch (error) {
      setWorkspaceActionError(`Could not create the note: ${String(error)}`);
    }
  }, []);

  // A second click while the picker is up must not open another picker.
  const imagePickerOpenRef = useRef(false);
  const handleImportImage = useCallback(async () => {
    if (imagePickerOpenRef.current) return;
    imagePickerOpenRef.current = true;
    try {
      const selected = await openDialog({
        multiple: false,
        title: 'Import Picture or Drawing',
        filters: [{ name: 'Images', extensions: ['png', 'jpg', 'jpeg', 'gif', 'webp', 'svg'] }],
      });
      imagePickerOpenRef.current = false;
      if (!selected || typeof selected !== 'string') return;
      await importImageAndOpenEditor(selected);
    } catch (error) {
      setWorkspaceActionError(`Could not import the image: ${String(error)}`);
    } finally {
      imagePickerOpenRef.current = false;
    }
  }, []);

  const handleNewDrawing = useCallback(async () => {
    try {
      await createDrawingAndOpenEditor();
    } catch (error) {
      setWorkspaceActionError(`Could not create the drawing: ${String(error)}`);
    }
  }, []);

  useAppShortcut({ ...APP_SHORTCUTS.newNote, handler: () => { void handleNewNote('note', 'note'); } });
  useAppShortcut({ ...APP_SHORTCUTS.openSearch, handler: openSearchViewAndFocusQuery });

  return (
    <div className={workspaceClassName}>
      <UnlockPinModal />
      <MassDeletionDialog />
      <PlaceInBookDialogHost />
      <Sidebar
        onNewNote={handleNewNote}
        onImportImage={handleImportImage}
        onNewDrawing={handleNewDrawing}
        onSwitchBook={handleSwitchBook}
        switchingBook={switchingBook}
        isMobileOpen={mobileSidebarOpen}
        onClose={() => setMobileSidebarOpen(false)}
        isDesktopCollapsed={desktopSidebarHidden}
        onDesktopCollapse={() => setDesktopSidebarCollapsed(true)}
      />
      {desktopSidebarHidden && (
        <button
          className="desktop-sidebar-tab"
          type="button"
          onClick={() => setDesktopSidebarCollapsed(false)}
          aria-label="Show navigation"
          aria-expanded={!desktopSidebarCollapsed}
        >
          <Icon name="chevron_right" size={18} />
        </button>
      )}
      {/* Loading, empty and error states without an in-flow menu still need navigation. */}
      <button
        className="mobile-sidebar-toggle"
        type="button"
        onClick={() => setMobileSidebarOpen(true)}
        aria-label="Open navigation"
        aria-expanded={mobileSidebarOpen}
      >
        <Icon name="menu" size={22} />
      </button>
      {mobileSidebarOpen && (
        <button
          className="mobile-sidebar-backdrop"
          type="button"
          aria-label="Close navigation"
          onClick={() => setMobileSidebarOpen(false)}
        />
      )}
      <main className="workspace-main">
        <NoteLoadIssuesBanner />
        <WorkspaceNoticeBanner />
        <CloudReconnectNoticeBanner />
        {workspaceActionError && (
          <DismissibleErrorBanner message={workspaceActionError} onDismiss={() => setWorkspaceActionError(null)} />
        )}
        {view === 'editor' && editingNoteId ? (
          <Editor noteId={editingNoteId} initialMode={editingMode} bookSwitchRef={editorBookSwitch} />
        ) : view === 'book' ? (
          <BookView key={externalChangeRevision} />
        ) : view === 'category' ? (
          <CategoryView key={externalChangeRevision} />
        ) : view === 'search' ? (
          <SearchView />
        ) : view === 'graph' ? (
          <GraphView key={externalChangeRevision} />
        ) : view === 'worlds' ? (
          <WorldView />
        ) : view === 'privacy' ? (
          <PrivacyView />
        ) : view === 'trash' ? (
          <TrashView key={externalChangeRevision} />
        ) : view === 'packs' ? (
          <PacksView />
        ) : view === 'text_import' ? (
          <TextImportView />
        ) : view === 'stats' ? (
          <StatsView key={externalChangeRevision} />
        ) : view === 'style_cards' ? (
          <StyleCardsView />
        ) : view === 'settings' ? (
          <SettingsView />
        ) : view === 'diagnostics' ? (
          <Diagnostics />
        ) : view === 'duplicate_review' ? (
          <DuplicateReview key={externalChangeRevision} />
        ) : (
          <UnsortedQueue key={externalChangeRevision} />
        )}
      </main>
      <LlmJobTray />
      <UnsavedEditNotice />
    </div>
  );
}
