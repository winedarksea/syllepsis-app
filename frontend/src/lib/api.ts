// Typed wrappers around tauri invoke. Each function mirrors a #[tauri::command] on the
// Rust side. Replace with tauri-specta generated bindings once binding generation is wired.

import { invoke } from './ipcTiming';
import type {
  BookInfo, TrackedBookInfo, Category, CategoryListing, NoteDto, ObjectType, RenderItem, RenderNoteMarkdownRequest,
  NoteNeighbors, NoteNeighborSummary, NoteTitleEntry, NoteEmbeddingDetails, MergeNotesRequest, MergeNotesResult, MergeDraft, MergeCommitRequest, MergeUnifyJobRequest, MergeUnifyJobResult, SplitNoteRequest, SplitNoteResult, ExtractNoteRangeRequest, ExtractNoteRangeResult, HeadingSplitPoint,
  SearchResults, RelatedNote, EmbeddingDiagnostics, OverlapCandidate, DuplicateReviewPair, CategoryEmbeddingStats,
  GraphAnalysisRequest, GraphAnalysisResult,
  LlmRouteStatus, LlmTask, QueuedLlmJobRequest, QueuedLlmJobResult,
  CloudLlmConnectionTestResult, CloudLlmModel, CloudLlmProviderDescriptor, CloudLlmProviderSettings,
  ModelManifest, ModelDownloadReport, LocalModelAvailability,
  BuildInfo, BookConfig, PrivacyConfig, SyncConfig, SearchConfig, CleanupConfig, LlmConfig, PublishConfig,
  EmbeddingConfig, LocalAiDevicePolicy, LocalAiStatus,
  GitStatusDto, GitCommandReport, OperationalActivitySummary, NoteSyncActivity,
  CloudSyncProviderDescriptor, CloudSyncProviderStatus, CloudSyncDisconnectResult, CloudSyncConnectStart, CloudBookListing,
  DeleteCurrentBookReport, DeletionOverride, ForgetSyncStateReport, MassDeletionRefusal, SyncReport,
  World, Overlay, LookupEntry, CreateImageWorldRequest, WorldDeletionImpact,
  LockMode, PolicyOverview, TrashPurgeOutcome, RestoredNote,
  PinLockStatus,
  ExportSpec, ExportPackResult, ExportPreview, ImportRecoveryCopy, PackManifest, ImportPreview, ImportOptions, ImportReport,
  PublishReport, GitignoreReport,
  BookStats, SidebarSummary, StyleCard, CrossBookNote, SearchFilter, CreateNoteOptions, NoteVisibility, NoteLoadIssue,
  TextImportOptions, TextImportPreview, TextImportCommitRequest, TextImportReport,
  TextImportPreviewItem, TextImportCategorySuggestion, TextImportLlmChunk,
  ImportDuplicateCheckItem, ImportDuplicateCheckReport,
  ImportLlmChunkRequest, ImportLlmJobResult,
  PluginDescriptor, CommentaryKind, CommentarySummary, ApplyCommentaryOptions,
  SearchApiStatus,
  SearchApiOverview,
  ApiSearchHit,
  NoteStatus, TableData, NoteBacklink, TaskEntry, TaskListScope, CompletionLog,
  FinishTaskWithFollowUpRequest, FinishTaskWithFollowUpOutcome, UnfinishedFollowUp, WorkflowStatusChangeOutcome, WordingComparison, TextWordingComparison,
  ImportBatchSummary,
  NoteChecklist, SavedChecklistItem, CreateOpenQuestionRequest, OpenQuestion,
} from '../types';
import { toChecklistTickError } from './checklistTickErrors';
import { toConfigUpdateError } from './configUpdateErrors';
import { toTableDataSaveError } from './tableDataSaveErrors';
import { localDateString } from './localDate';

/** Sent with every config update: the book and `_config.yaml` revision the form was loaded from
 * (`BookConfig.book_id` / `config_revision`). */
export interface ConfigSaveExpectation {
  expectedBookId: string;
  expectedConfigRevision: string;
}

/** Resolves to the revision of the CSV written; a file changed since `expectedCsvRevision` rejects
 * with `StaleTableDataError` and is left untouched. */
async function invokeTableDataSave(noteId: string, rows: string[][], expectedCsvRevision: string): Promise<string> {
  try {
    return await invoke<string>('save_table_data', { noteId, rows, expectedCsvRevision });
  } catch (error) {
    throw toTableDataSaveError(error);
  }
}

async function invokeChecklistTick(noteId: string, itemIndex: number, checked: boolean, expectedRevision: string): Promise<SavedChecklistItem> {
  try {
    return await invoke<SavedChecklistItem>('set_checklist_item_checked', { noteId, itemIndex, checked, expectedRevision });
  } catch (error) {
    throw toChecklistTickError(error);
  }
}

async function invokeConfigUpdate(command: string, args: Record<string, unknown>): Promise<BookConfig> {
  try {
    return await invoke<BookConfig>(command, args);
  } catch (error) {
    throw toConfigUpdateError(error);
  }
}

/** Mirrors core's `LIST_BODY_PREVIEW_MAX_CHARS`: body characters a list preview keeps. */
export const LIST_BODY_PREVIEW_MAX_CHARS = 240;

export const api = {
  getBuildInfo: () => invoke<BuildInfo>('get_build_info'),
  /** Zips the app's log files to `path`; resolves to the number of files included. */
  exportLogs: (path: string) => invoke<number>('export_logs', { path }),

  // Book config / settings. Updaters replace a whole sub-config — always pass the complete
  // object read from getBookConfig (omitted fields fall back to serde defaults, not disk values) —
  // and the `book_id` / `config_revision` it came with. A save against a since-changed
  // `_config.yaml` rejects with `StaleConfigError`, against an unparseable one with
  // `UnparseableConfigError` (see configUpdateErrors.ts); other failures (including a save meant
  // for a book that is no longer open) reject with a message.
  getBookConfig: () => invoke<BookConfig>('get_book_config'),
  updatePrivacyConfig: (privacy: PrivacyConfig, expected: ConfigSaveExpectation) =>
    invokeConfigUpdate('update_privacy_config', { privacy, ...expected }),
  updateSyncConfig: (sync: SyncConfig, expected: ConfigSaveExpectation) =>
    invokeConfigUpdate('update_sync_config', { sync, ...expected }),
  updateSearchConfig: (search: SearchConfig, expected: ConfigSaveExpectation) =>
    invokeConfigUpdate('update_search_config', { search, ...expected }),
  updateCleanupConfig: (cleanup: CleanupConfig, expected: ConfigSaveExpectation) =>
    invokeConfigUpdate('update_cleanup_config', { cleanup, ...expected }),
  updateLlmConfig: (llm: LlmConfig, expected: ConfigSaveExpectation) =>
    invokeConfigUpdate('update_llm_config', { llm, ...expected }),
  updateEmbeddingConfig: (embedding: EmbeddingConfig, expected: ConfigSaveExpectation) =>
    invokeConfigUpdate('update_embedding_config', { embedding, ...expected }),
  updatePublishConfig: (publish: PublishConfig, expected: ConfigSaveExpectation) =>
    invokeConfigUpdate('update_publish_config', { publish, ...expected }),
  getLocalAiDevicePolicy: () =>
    invoke<LocalAiDevicePolicy>('get_local_ai_device_policy'),
  updateLocalAiDevicePolicy: (policy: LocalAiDevicePolicy) =>
    invoke<LocalAiDevicePolicy>('update_local_ai_device_policy', { policy }),

  openBook: (path: string) => invoke<BookInfo>('open_book', { path }),
  listTrackedBooks: () => invoke<TrackedBookInfo[]>('list_tracked_books'),
  forgetTrackedBook: (path: string) => invoke<void>('forget_tracked_book', { path }),
  // The cover emoji (`_book.md` `cover`); null when unset or not displayable. Rejects when
  // `expectedBookId` is no longer the open book.
  getBookCover: (expectedBookId: string) =>
    invoke<string | null>('get_book_cover', { expectedBookId }),
  // Blank or null clears it. Resolves to the saved (trimmed) value.
  setBookCover: (expectedBookId: string, cover: string | null) =>
    invoke<string | null>('set_book_cover', { expectedBookId, cover }),
  platformBooksFolder: () => invoke<string | null>('platform_books_folder'),
  createBookInParent: (parentPath: string, name: string, language?: string, location?: string) =>
    invoke<BookInfo>('create_book_in_parent', {
      parentPath,
      name,
      language: language ?? null,
      location: location ?? null,
    }),

  bookView: () => invoke<RenderItem[]>('book_view'),
  unsortedNotes: () => invoke<NoteDto[]>('unsorted_notes'),
  /** Categories plus the Notebox count from one note scan; what the sidebar refresh needs. */
  sidebarSummary: () => invoke<SidebarSummary>('sidebar_summary'),
  getNote: (id: string) => invoke<NoteDto>('get_note', { id }),
  renderNoteMarkdown: (request: RenderNoteMarkdownRequest) =>
    invoke<string>('render_note_markdown', { request }),
  noteNeighbors: (noteId: string) => invoke<NoteNeighbors>('note_neighbors', { noteId }),
  /** Every note in Book View order (id, title, summary line), for Prev/Next. A whole-book read. */
  bookOrder: () => invoke<NoteNeighborSummary[]>('book_order'),
  /** Every visible note without its body, in `listNotes` order (autocomplete, position picker). */
  listNoteTitles: () => invoke<NoteTitleEntry[]>('list_note_titles'),
  listNotes: (visibility?: NoteVisibility) =>
    invoke<NoteDto[]>('list_notes', { visibility: visibility ?? null }),
  /** `listNotes` with each body cut to a short preview for list cards (`body_is_preview`; the
   * backend refuses to save such a DTO). Only these carry `checklist`, counted from the whole body. */
  listNotePreviews: (visibility?: NoteVisibility) =>
    invoke<NoteDto[]>('list_notes', { visibility: visibility ?? null, bodyPreview: true }),
  noteLoadIssues: () => invoke<NoteLoadIssue[]>('note_load_issues'),
  /** One write: a category in `options.categories` that does not exist refuses the create and
   * leaves nothing behind. `options.body` replaces the classification's starter text. */
  createNote: (objectType: ObjectType, title: string, inheritFrom?: string, options?: CreateNoteOptions) =>
    invoke<NoteDto>('create_note', {
      objectType,
      title,
      inheritFrom: inheritFrom ?? null,
      options: options ?? null,
    }),
  updateNote: (note: NoteDto) => invoke<NoteDto>('update_note', { note }),
  /** Metadata-only status write. A reopening (Done or Cancelled to an open status, judged from the
   * stored note) comes back with `reopening_undo_token` for `undoTaskReopening`. */
  setNoteWorkflowStatus: (id: string, status: NoteStatus | null, todayDate: string) =>
    invoke<WorkflowStatusChangeOutcome>('set_note_workflow_status', { id, status, todayDate }),
  /** Every visible task (to-do kind or any status; `all_notes` adds the rest), newest update
   * first; `aged_out` is measured against `todayDate` (the user's local day). A whole-book read. */
  taskList: (todayDate: string = localDateString(), scope: TaskListScope = 'tasks') =>
    invoke<TaskEntry[]>('task_list', { todayDate, scope }),
  /** Finished tasks: Done by completion day (newest first), undated Done, and Cancelled.
   * `includeArchived` adds archived tasks (marked `archived`); hidden and trashed ones never. */
  completionLog: (todayDate: string = localDateString(), includeArchived = false) =>
    invoke<CompletionLog>('completion_log', { todayDate, includeArchived }),
  /** Put a task back as it was before the reopening `token` names; core restores what it captured.
   * Rejects with `conflict: ...` (nothing written) when the task changed since, or the Undo expired. */
  undoTaskReopening: (noteId: string, token: string) =>
    invoke<NoteDto>('undo_task_reopening', { noteId, token }),
  /** Create the follow-up to-do, then mark the task done. Resend the same request (same
   * `follow_up_ulid`) to retry: it reuses the follow-up an earlier attempt wrote. */
  /** The follow-up an interrupted finish saved without closing `originalId`, or null. Reads every note. */
  findUnfinishedFollowUp: (originalId: string) =>
    invoke<UnfinishedFollowUp | null>('find_unfinished_follow_up', { originalId }),
  finishTaskWithFollowUp: (request: FinishTaskWithFollowUpRequest) =>
    invoke<FinishTaskWithFollowUpOutcome>('finish_task_with_follow_up', { request }),
  /** A note's checklist items and the revision a tick must send back. Rejects for a PIN-locked note. */
  noteChecklist: (noteId: string) => invoke<NoteChecklist>('note_checklist', { noteId }),
  /** Tick one item by index; never changes the task's status. Rejects with `StaleChecklistError`
   * (nothing written) when the checklist changed since `expectedRevision` was read. */
  setChecklistItemChecked: invokeChecklistTick,
  /** Open and resolved questions about two notes, newest first. One whose note is hidden, locked or
   * in the trash is left out until the note is back. */
  listOpenQuestions: () => invoke<OpenQuestion[]>('list_open_questions'),
  createOpenQuestion: (request: CreateOpenQuestionRequest) =>
    invoke<OpenQuestion>('create_open_question', { request }),
  updateOpenQuestionText: (id: string, text: string) =>
    invoke<OpenQuestion>('update_open_question_text', { id, text }),
  resolveOpenQuestion: (id: string) => invoke<OpenQuestion>('resolve_open_question', { id }),
  reopenOpenQuestion: (id: string) => invoke<OpenQuestion>('reopen_open_question', { id }),
  deleteOpenQuestion: (id: string) => invoke<void>('delete_open_question', { id }),
  /** Every import batch with its review progress (derived from note state), newest first. */
  importBatches: () => invoke<ImportBatchSummary[]>('import_batches'),
  forkNote: (id: string) => invoke<NoteDto>('fork_note', { id }),
  exportHtml: (path: string) => invoke<void>('export_html', { path }),
  exportMarkdownToFile: (path: string) => invoke<void>('export_markdown_to_file', { path }),
  bookStats: () => invoke<BookStats>('book_stats'),
  importAsset: (sourcePath: string) => invoke<string>('import_asset', { sourcePath }),
  importImageObject: (sourcePath: string, title?: string) =>
    invoke<NoteDto>('import_image_object', { sourcePath, title: title ?? null }),
  assetData: (assetUuid: string) => invoke<string | null>('asset_data', { assetUuid }),
  createDrawing: (title: string) => invoke<NoteDto>('create_drawing', { title }),
  saveDrawingSvg: (noteId: string, svg: string) =>
    invoke<NoteDto>('save_drawing_svg', { noteId, svg }),
  readDrawingSvg: (noteId: string) => invoke<string>('read_drawing_svg', { noteId }),
  readTableData: (noteId: string) => invoke<TableData>('read_table_data', { noteId }),
  saveTableData: invokeTableDataSave,
  noteEmbeddingDetails: (noteId: string) =>
    invoke<NoteEmbeddingDetails>('note_embedding_details', { noteId }),
  prepareMerge: (request: MergeNotesRequest) => invoke<MergeDraft>('prepare_merge', { request }),
  /** Rejects with a `conflict: ...` error when any participant changed since `prepareMerge`. */
  commitMerge: (request: MergeCommitRequest) => invoke<MergeNotesResult>('commit_merge', { request }),
  /** Queue an AI draft of the merged body; poll with `getMergeUnifyJob`. */
  enqueueMergeUnifyJob: (request: MergeUnifyJobRequest) =>
    invoke<MergeUnifyJobResult>('enqueue_merge_unify_job', { request }),
  getMergeUnifyJob: (jobId: string) => invoke<MergeUnifyJobResult | null>('get_merge_unify_job', { jobId }),
  /** Forget the job (cancelling it if live) so its draft text does not outlive the preview. */
  discardMergeUnifyJob: (jobId: string) => invoke<void>('discard_merge_unify_job', { jobId }),
  /** The id a link to `id` should open (following `merged_into`), or null when nothing exists. */
  resolveNoteLink: (id: string) => invoke<string | null>('resolve_note_link', { id }),
  /** Notes linking to `id` (note links and legacy `@id` mentions, merges followed), title-sorted. */
  noteBacklinks: (id: string) => invoke<NoteBacklink[]>('note_backlinks', { id }),
  splitNote: (request: SplitNoteRequest) => invoke<SplitNoteResult>('split_note', { request }),
  extractNoteRange: (request: ExtractNoteRangeRequest) => invoke<ExtractNoteRangeResult>('extract_note_range', { request }),
  noteHeadingSplitPoints: (body: string) => invoke<HeadingSplitPoint[]>('note_heading_split_points', { body }),
  listCommentary: (parentNoteId: string, includeResolved = false) =>
    invoke<CommentarySummary[]>('list_commentary', { parentNoteId, includeResolved }),
  createCommentary: (parentNoteId: string, kind: CommentaryKind, body: string) =>
    invoke<NoteDto>('create_commentary', { parentNoteId, kind, body }),
  applyCommentary: (commentaryId: string, options?: ApplyCommentaryOptions) =>
    invoke<NoteDto>('apply_commentary', { commentaryId, options: options ?? null }),
  dismissCommentary: (commentaryId: string) =>
    invoke<NoteDto>('dismiss_commentary', { commentaryId }),
  pinCommentary: (commentaryId: string) =>
    invoke<NoteDto>('pin_commentary', { commentaryId }),

  allCategories: () => invoke<CategoryListing[]>('all_categories'),
  createCategory: (category: Category) => invoke<void>('create_category', { category }),
  deleteCategory: (name: string) => invoke<void>('delete_category', { name }),
  categoryEmbeddingStats: (name: string) => invoke<CategoryEmbeddingStats>('category_embedding_stats', { name }),

  // Search & embeddings
  search: (query: string, filter: SearchFilter, options: { lexicalOnly?: boolean } = {}) =>
    invoke<SearchResults>('search', { query, filter, lexicalOnly: options.lexicalOnly ?? false }),
  /** Warm the search corpus, index and query model (Search opened); resolves before the model loads. */
  prepareSearch: () => invoke<void>('prepare_search'),
  relatedNotes: (id: string) => invoke<RelatedNote[]>('related_notes', { id }),
  embeddingDiagnostics: () => invoke<EmbeddingDiagnostics>('embedding_diagnostics'),
  overlapCandidates: (id: string) => invoke<OverlapCandidate[]>('overlap_candidates', { id }),
  duplicateReviewQueue: () => invoke<DuplicateReviewPair[]>('duplicate_review_queue'),
  dismissDuplicatePair: (firstId: string, secondId: string) =>
    invoke<void>('dismiss_duplicate_pair', { firstId, secondId }),
  /** Appends "See also: [title](syllepsis://note/toId)" to `fromId` and returns the saved note. */
  /** Where the words of two notes differ; null when either is PIN-locked. */
  compareNoteWording: (firstId: string, secondId: string) =>
    invoke<WordingComparison | null>('compare_note_wording', { firstId, secondId }),
  /** Where the words of two texts the client holds differ (a found passage and the draft). */
  compareTextWording: (ownText: string, otherText: string) =>
    invoke<TextWordingComparison>('compare_text_wording', { ownText, otherText }),
  linkDuplicatePair: (fromId: string, toId: string) =>
    invoke<NoteDto>('link_duplicate_pair', { fromId, toId }),
  localAiStatus: () => invoke<LocalAiStatus>('local_ai_status'),
  enqueueAllStaleEmbeddings: () => invoke<number>('enqueue_all_stale_embeddings'),
  noteEditingFinished: (noteId: string) =>
    invoke<void>('note_editing_finished', { noteId }),
  graphAnalysis: (request: GraphAnalysisRequest) =>
    invoke<GraphAnalysisResult>('graph_analysis', { request }),
  searchAcrossBooks: (query: string) => invoke<CrossBookNote[]>('search_across_books', { query }),

  // LLM
  llmRouteStatuses: () => invoke<LlmRouteStatus[]>('llm_route_statuses'),
  /** Built-in system prompt per task, shown beside a book's override in Settings. */
  llmDefaultPrompts: () => invoke<Partial<Record<LlmTask, string>>>('llm_default_prompts'),
  cloudLlmProviderDescriptors: () =>
    invoke<CloudLlmProviderDescriptor[]>('cloud_llm_provider_descriptors'),
  saveCloudLlmProviderSettings: (settings: CloudLlmProviderSettings) =>
    invoke<void>('save_cloud_llm_provider_settings', { settings }),
  clearCloudLlmProviderSettings: (provider: string) =>
    invoke<void>('clear_cloud_llm_provider_settings', { provider }),
  testCloudLlmProviderConnection: (settings: CloudLlmProviderSettings) =>
    invoke<CloudLlmConnectionTestResult>('test_cloud_llm_provider_connection', { settings }),
  listCloudLlmProviderModels: (provider: string) =>
    invoke<CloudLlmModel[]>('list_cloud_llm_provider_models', { provider }),
  enqueueLlmJob: (request: QueuedLlmJobRequest) =>
    invoke<QueuedLlmJobResult>('enqueue_llm_job', { request }),
  listLlmJobs: () => invoke<QueuedLlmJobResult[]>('list_llm_jobs'),
  listAllLlmJobs: () => invoke<QueuedLlmJobResult[]>('list_all_llm_jobs'),
  dismissLlmJobResult: (jobId: string) =>
    invoke<void>('dismiss_llm_job_result', { jobId }),
  cancelLlmJob: (jobId: string) => invoke<QueuedLlmJobResult>('cancel_llm_job', { jobId }),
  builtinModelManifests: () => invoke<ModelManifest[]>('builtin_model_manifests'),
  localModelAvailability: () => invoke<LocalModelAvailability>('local_model_availability'),
  downloadBuiltinModel: (modelId: string) =>
    invoke<ModelDownloadReport>('download_builtin_model', { modelId }),
  removeLocalEmbeddingModel: () => invoke<void>('remove_local_embedding_model'),

  // Spatial worlds & overlays (Phase 5)
  listWorlds: () => invoke<World[]>('list_worlds'),
  createImageWorld: (request: CreateImageWorldRequest) =>
    invoke<World>('create_image_world', { request }),
  worldDeletionImpact: (id: string) =>
    invoke<WorldDeletionImpact>('world_deletion_impact', { id }),
  deleteWorld: (id: string) => invoke<void>('delete_world', { id }),
  worldOverlay: (worldId: string) => invoke<Overlay>('world_overlay', { worldId }),
  worldBackdrop: (worldId: string) => invoke<string | null>('world_backdrop', { worldId }),
  locationLookup: () => invoke<LookupEntry[]>('location_lookup'),

  // Privacy & lifecycle (Phase 6)
  policyOverview: () => invoke<PolicyOverview>('policy_overview'),
  setNoteHidden: (id: string, hidden: boolean) =>
    invoke<NoteDto>('set_note_hidden', { id, hidden }),
  setNoteExcludeFromSearch: (id: string, exclude: boolean) =>
    invoke<NoteDto>('set_note_exclude_from_search', { id, exclude }),
  setNoteExcludeFromPublish: (id: string, exclude: boolean) =>
    invoke<NoteDto>('set_note_exclude_from_publish', { id, exclude }),
  setNoteArchived: (id: string, archived: boolean) =>
    invoke<NoteDto>('set_note_archived', { id, archived }),
  /** "Keep as reference": out of the Notebox's To place and badge, still searchable. */
  setNoteReferenceOnly: (id: string, referenceOnly: boolean) =>
    invoke<NoteDto>('set_note_reference_only', { id, referenceOnly }),
  setNoteLock: (id: string, mode: LockMode) => invoke<NoteDto>('set_note_lock', { id, mode }),
  cancelNoteUnlockRequest: (id: string) => invoke<NoteDto>('cancel_note_unlock_request', { id }),
  noteUnlockEffectiveAt: (id: string) =>
    invoke<string | null>('note_unlock_effective_at', { id }),
  setCategoryHidden: (name: string, hidden: boolean) =>
    invoke<void>('set_category_hidden', { name, hidden }),
  setCategoryHideTaggedNotes: (name: string, hide: boolean) =>
    invoke<void>('set_category_hide_tagged_notes', { name, hide }),
  categoryTaggedNoteCount: (name: string) =>
    invoke<number>('category_tagged_note_count', { name }),
  categoryHiddenNoteCount: (name: string) =>
    invoke<number>('category_hidden_note_count', { name }),
  setCategoryExcludeFromSearch: (name: string, exclude: boolean) =>
    invoke<void>('set_category_exclude_from_search', { name, exclude }),
  setCategoryExcludeFromPublish: (name: string, exclude: boolean) =>
    invoke<void>('set_category_exclude_from_publish', { name, exclude }),
  requestDeletion: (id: string) => invoke<NoteDto>('request_deletion', { id }),
  restoreNote: (id: string) => invoke<RestoredNote>('restore_note', { id }),
  purgeExpired: () => invoke<TrashPurgeOutcome>('purge_expired'),
  purgeAllTrash: () => invoke<TrashPurgeOutcome>('purge_all_trash'),
  deleteImageObjectNow: (id: string) => invoke<void>('delete_image_object_now', { id }),

  // PIN-locked notes
  getPinLockStatus: () => invoke<PinLockStatus>('get_pin_lock_status'),
  setBookPin: (pin: string, hint?: string | null) =>
    invoke<PinLockStatus>('set_book_pin', { pin, hint: hint ?? null }),
  unlockBook: (pin: string, remember: boolean) =>
    invoke<PinLockStatus>('unlock_book', { pin, remember }),
  unlockBookWithDeviceCredential: () =>
    invoke<PinLockStatus>('unlock_book_with_device_credential'),
  lockBookNow: () => invoke<PinLockStatus>('lock_book_now'),
  changeBookPin: (oldPin: string, newPin: string, hint?: string | null) =>
    invoke<PinLockStatus>('change_book_pin', { oldPin, newPin, hint: hint ?? null }),
  removeBookPin: (pin: string) => invoke<PinLockStatus>('remove_book_pin', { pin }),
  setNotePinLocked: (id: string, locked: boolean) =>
    invoke<NoteDto>('set_note_pin_locked', { id, locked }),

  // Knowledge packs (Phase 6)
  exportPack: (spec: ExportSpec, path: string) =>
    invoke<ExportPackResult>('export_pack', { spec, path }),
  previewPackExport: (spec: ExportSpec) => invoke<ExportPreview>('preview_pack_export', { spec }),
  readPackManifest: (path: string) => invoke<PackManifest>('read_pack_manifest', { path }),
  previewPack: (path: string) => invoke<ImportPreview>('preview_pack', { path }),
  importPack: (path: string, options: ImportOptions) =>
    invoke<ImportReport>('import_pack', { path, options }),
  importPackAsBook: (packPath: string, parentPath: string, bookName: string) =>
    invoke<BookInfo>('import_pack_as_book', {
      packPath,
      parentPath,
      bookName,
    }),

  // Text import
  saveImportRecoveryCopy: (sourceText: string) => invoke<string>('save_import_recovery_copy', { sourceText }),
  readImportRecoveryCopy: () => invoke<ImportRecoveryCopy | null>('read_import_recovery_copy'),
  deleteImportRecoveryCopy: () => invoke<void>('delete_import_recovery_copy'),
  readTextImportFile: (path: string) => invoke<string>('read_text_import_file', { path }),
  previewTextImport: (sourceText: string, options: TextImportOptions) =>
    invoke<TextImportPreview>('preview_text_import', { sourceText, options }),
  commitTextImport: (request: TextImportCommitRequest) =>
    invoke<TextImportReport>('commit_text_import', { request }),
  suggestTextImportCategories: (items: TextImportPreviewItem[], max: number) =>
    invoke<TextImportCategorySuggestion[]>('suggest_text_import_categories', { items, max }),
  checkTextImportDuplicates: (scopeId: string, items: ImportDuplicateCheckItem[]) =>
    invoke<ImportDuplicateCheckReport>('check_text_import_duplicates', { scopeId, items }),
  cancelTextImportDuplicateChecks: (scopeId: string) =>
    invoke<void>('cancel_text_import_duplicate_checks', { scopeId }),
  chunkTextImportForLlm: (items: TextImportPreviewItem[], maxChars: number) =>
    invoke<TextImportLlmChunk[]>('chunk_text_import_for_llm', { items, maxChars }),
  enqueueImportLlmChunk: (request: ImportLlmChunkRequest) =>
    invoke<ImportLlmJobResult>('enqueue_import_llm_chunk', { request }),
  getImportLlmJob: (jobId: string) =>
    invoke<ImportLlmJobResult | null>('get_import_llm_job', { jobId }),
  clearImportLlmJobs: () => invoke<void>('clear_import_llm_jobs'),
  cancelImportLlmJob: (jobId: string) =>
    invoke<ImportLlmJobResult>('cancel_import_llm_job', { jobId }),

  // Plugins (WASM)
  listPlugins: () => invoke<PluginDescriptor[]>('list_plugins'),
  setPluginEnabled: (pluginId: string, enabled: boolean) =>
    invoke<void>('set_plugin_enabled', { pluginId, enabled }),
  installUserPlugin: (sourcePath: string) => invoke<string>('install_user_plugin', { sourcePath }),
  runRenderPlugin: (language: string, code: string) =>
    invoke<string>('run_render_plugin', { language, code }),
  previewPluginImport: (pluginId: string, path: string, options: TextImportOptions) =>
    invoke<TextImportPreview>('preview_plugin_import', { pluginId, path, options }),

  // Publishing & serving (Phase 6)
  publishSite: (outDir: string) => invoke<PublishReport>('publish_site', { outDir }),
  refreshPrivateGitignore: () => invoke<GitignoreReport>('refresh_private_gitignore'),

  // Sync, git, file-watch, managed cloud
  gitStatus: () => invoke<GitStatusDto>('git_status'),
  gitPull: () => invoke<GitCommandReport>('git_pull'),
  operationalActivitySummary: () =>
    invoke<OperationalActivitySummary>('operational_activity_summary'),
  noteSyncActivity: (noteId: string) =>
    invoke<NoteSyncActivity | null>('note_sync_activity', { noteId }),
  cloudSyncProviderDescriptors: () =>
    invoke<CloudSyncProviderDescriptor[]>('cloud_sync_provider_descriptors'),
  cloudSyncProviderStatuses: () =>
    invoke<CloudSyncProviderStatus[]>('cloud_sync_provider_statuses'),
  connectCloudSyncProvider: (provider: string) =>
    invoke<CloudSyncConnectStart>('connect_cloud_sync_provider', { provider }),
  disconnectCloudSyncProvider: (provider: string) =>
    invoke<CloudSyncDisconnectResult>('disconnect_cloud_sync_provider', { provider }),
  activateCloudSyncProvider: (provider: string) =>
    invoke<CloudSyncProviderStatus>('activate_cloud_sync_provider', { provider }),
  listCloudBooks: (provider: string) =>
    invoke<CloudBookListing>('list_cloud_books', { provider }),
  // Fire-and-forget: the sync runs off the IPC worker and reports back via the
  // `cloud-sync-finished` event (see CloudSyncFinished).
  syncManagedCloudNow: (provider: string, deletionOverride: DeletionOverride = { kind: 'none' }) =>
    invoke<void>('sync_managed_cloud_now', { provider, deletionOverride }),
  // Rejects with a SyncPassFailure (not a string), so a mass-deletion refusal stays structured.
  syncToFolder: (remotePath: string, deletionOverride: DeletionOverride = { kind: 'none' }) =>
    invoke<SyncReport>('sync_to_folder', { remotePath, deletionOverride }),
  forgetSyncState: (provider: string) =>
    invoke<ForgetSyncStateReport>('forget_sync_state', { provider }),
  // The open notebook's unanswered mass-deletion refusals, one per provider at most.
  pendingMassDeletionRefusals: () =>
    invoke<MassDeletionRefusal[]>('pending_mass_deletion_refusals'),
  openCloudBook: (provider: string, bookId: string, remoteRoot: string, layout: string, parentPath: string) =>
    invoke<BookInfo>('open_cloud_book', { provider, bookId, remoteRoot, layout, parentPath }),
  deleteCurrentBook: (expectedBookName: string) =>
    invoke<DeleteCurrentBookReport>('delete_current_book', { expectedBookName }),

  // Style cards
  listStyleCards: () => invoke<StyleCard[]>('list_style_cards'),
  saveStyleCard: (card: StyleCard) => invoke<StyleCard>('save_style_card', { card }),
  deleteStyleCard: (id: string) => invoke<void>('delete_style_card', { id }),

  // Local search API
  searchApiStatus: () => invoke<SearchApiStatus>('search_api_status'),
  setSearchApiEnabled: (enabled: boolean) =>
    invoke<SearchApiStatus>('set_search_api_enabled', { enabled }),
  regenerateSearchApiToken: () => invoke<SearchApiStatus>('regenerate_search_api_token'),
  searchApiOverview: () => invoke<SearchApiOverview>('search_api_overview'),
  searchApiSampleSearch: (query: string, maxHits: number) =>
    invoke<ApiSearchHit[]>('search_api_sample_search', { query, maxHits }),
};
