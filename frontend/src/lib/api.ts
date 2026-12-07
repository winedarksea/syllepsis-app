// Typed wrappers around tauri invoke. Each function mirrors a #[tauri::command] on the
// Rust side. Replace with tauri-specta generated bindings once binding generation is wired.

import { invoke } from '@tauri-apps/api/core';
import type {
  BookInfo, TrackedBookInfo, Category, NoteDto, ObjectType, PriorEdge, RenderItem,
  NoteNeighbors, NoteTokenCount, NoteEmbeddingDetails, MergeNotesRequest, MergeNotesResult, MergeDraft, MergeCommitRequest, MergeUnifyJobRequest, MergeUnifyJobResult, SplitNoteRequest, SplitNoteResult,
  SearchResults, RelatedNote, EmbeddingDiagnostics, OverlapCandidate, DuplicateReviewPair, CategoryEmbeddingStats,
  GraphAnalysisRequest, GraphAnalysisResult,
  LlmStatus, LlmRouteStatus, QueuedLlmJobRequest, QueuedLlmJobResult,
  CloudLlmConnectionTestResult, CloudLlmModel, CloudLlmProviderDescriptor, CloudLlmProviderSettings,
  ModelManifest, ModelCacheStatus, ModelDownloadReport,
  BuildInfo, BookConfig, PrivacyConfig, SyncConfig, SearchConfig, CleanupConfig, LlmConfig, PublishConfig,
  EmbeddingConfig, LocalAiDevicePolicy, LocalAiStatus,
  GitStatusDto, GitCommandReport, SyncActivityEvent, OperationalActivitySummary, NoteSyncActivity,
  CloudSyncProviderDescriptor, CloudSyncProviderStatus, CloudSyncConnectStart, CloudBookListing,
  SyncReport, DeleteCurrentBookReport,
  World, Overlay, LookupEntry, ResolvedLocation, CreateImageWorldRequest, WorldDeletionImpact,
  LockMode, PolicyOverview, TrashPurgeOutcome, RestoredNote,
  PinLockStatus,
  ExportSpec, ExportPackResult, PackManifest, ImportPreview, ImportOptions, ImportReport,
  PublishReport, GitignoreReport,
  BookStats, StyleCard, CrossBookNote, SearchFilter, CreateNoteOptions, NoteVisibility, NoteLoadIssue,
  TextImportOptions, TextImportPreview, TextImportCommitRequest, TextImportReport,
  TextImportPreviewItem, TextImportCategorySuggestion, TextImportLlmChunk,
  ImportDuplicateCheckItem, ImportDuplicateCheckReport,
  ImportLlmChunkRequest, ImportLlmJobResult,
  PluginDescriptor, CommentaryKind, CommentarySummary, ApplyCommentaryOptions,
  SearchApiStatus,
  NoteStatus,
} from '../types';

export const api = {
  getVersion: () => invoke<string>('get_version'),
  getBuildInfo: () => invoke<BuildInfo>('get_build_info'),

  // Book config / settings. Updaters replace a whole sub-config — always pass the complete
  // object read from getBookConfig (omitted fields fall back to serde defaults, not disk values).
  getBookConfig: () => invoke<BookConfig>('get_book_config'),
  updatePrivacyConfig: (privacy: PrivacyConfig) =>
    invoke<BookConfig>('update_privacy_config', { privacy }),
  updateSyncConfig: (sync: SyncConfig) => invoke<BookConfig>('update_sync_config', { sync }),
  updateSearchConfig: (search: SearchConfig) =>
    invoke<BookConfig>('update_search_config', { search }),
  updateCleanupConfig: (cleanup: CleanupConfig) =>
    invoke<BookConfig>('update_cleanup_config', { cleanup }),
  updateLlmConfig: (llm: LlmConfig) => invoke<BookConfig>('update_llm_config', { llm }),
  updateEmbeddingConfig: (embedding: EmbeddingConfig) =>
    invoke<BookConfig>('update_embedding_config', { embedding }),
  updatePublishConfig: (publish: PublishConfig) =>
    invoke<BookConfig>('update_publish_config', { publish }),
  getLocalAiDevicePolicy: () =>
    invoke<LocalAiDevicePolicy>('get_local_ai_device_policy'),
  updateLocalAiDevicePolicy: (policy: LocalAiDevicePolicy) =>
    invoke<LocalAiDevicePolicy>('update_local_ai_device_policy', { policy }),

  openBook: (path: string) => invoke<BookInfo>('open_book', { path }),
  listTrackedBooks: () => invoke<TrackedBookInfo[]>('list_tracked_books'),
  forgetTrackedBook: (path: string) => invoke<void>('forget_tracked_book', { path }),
  createBook: (path: string, name: string, language?: string, location?: string) =>
    invoke<BookInfo>('create_book', {
      path,
      name,
      language: language ?? null,
      location: location ?? null,
    }),
  createBookInParent: (parentPath: string, name: string, language?: string, location?: string) =>
    invoke<BookInfo>('create_book_in_parent', {
      parentPath,
      name,
      language: language ?? null,
      location: location ?? null,
    }),

  bookView: () => invoke<RenderItem[]>('book_view'),
  unsortedNotes: () => invoke<NoteDto[]>('unsorted_notes'),
  getNote: (id: string) => invoke<NoteDto>('get_note', { id }),
  renderNoteMarkdown: (request: { noteId?: string | null; markdown?: string | null }) =>
    invoke<string>('render_note_markdown', { request }),
  noteNeighbors: (noteId: string) => invoke<NoteNeighbors>('note_neighbors', { noteId }),
  listNotes: (visibility?: NoteVisibility) =>
    invoke<NoteDto[]>('list_notes', { visibility: visibility ?? null }),
  noteLoadIssues: () => invoke<NoteLoadIssue[]>('note_load_issues'),
  createNote: (objectType: ObjectType, title: string, inheritFrom?: string, options?: CreateNoteOptions) =>
    invoke<NoteDto>('create_note', {
      objectType,
      title,
      inheritFrom: inheritFrom ?? null,
      options: options ?? null,
    }),
  updateNote: (note: NoteDto) => invoke<NoteDto>('update_note', { note }),
  setNoteWorkflowStatus: (id: string, status: NoteStatus | null, todayDate: string) =>
    invoke<NoteDto>('set_note_workflow_status', { id, status, todayDate }),
  setPrior: (id: string, prior: PriorEdge | null) =>
    invoke<NoteDto>('set_prior', { id, prior }),
  forkNote: (id: string) => invoke<NoteDto>('fork_note', { id }),
  exportMarkdown: () => invoke<string>('export_markdown'),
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
  readTableData: (noteId: string) => invoke<string[][]>('read_table_data', { noteId }),
  saveTableData: (noteId: string, rows: string[][]) =>
    invoke<void>('save_table_data', { noteId, rows }),
  noteTokenCount: (request: { noteId?: string | null; text?: string | null }) =>
    invoke<NoteTokenCount>('note_token_count', { request }),
  noteEmbeddingDetails: (noteId: string) =>
    invoke<NoteEmbeddingDetails>('note_embedding_details', { noteId }),
  prepareMerge: (request: MergeNotesRequest) => invoke<MergeDraft>('prepare_merge', { request }),
  /** Rejects with a `conflict: ...` error when any participant changed since `prepareMerge`. */
  commitMerge: (request: MergeCommitRequest) => invoke<MergeNotesResult>('commit_merge', { request }),
  /** Queue an AI draft of the merged body; poll with `getMergeUnifyJob`. */
  enqueueMergeUnifyJob: (request: MergeUnifyJobRequest) =>
    invoke<MergeUnifyJobResult>('enqueue_merge_unify_job', { request }),
  getMergeUnifyJob: (jobId: string) => invoke<MergeUnifyJobResult | null>('get_merge_unify_job', { jobId }),
  cancelMergeUnifyJob: (jobId: string) => invoke<MergeUnifyJobResult>('cancel_merge_unify_job', { jobId }),
  /** Forget the job (cancelling it if live) so its draft text does not outlive the preview. */
  discardMergeUnifyJob: (jobId: string) => invoke<void>('discard_merge_unify_job', { jobId }),
  /** The id a link to `id` should open (following `merged_into`), or null when nothing exists. */
  resolveNoteLink: (id: string) => invoke<string | null>('resolve_note_link', { id }),
  splitNote: (request: SplitNoteRequest) => invoke<SplitNoteResult>('split_note', { request }),
  listCommentary: (parentNoteId: string, includeResolved = false) =>
    invoke<CommentarySummary[]>('list_commentary', { parentNoteId, includeResolved }),
  getCommentary: (commentaryId: string) =>
    invoke<NoteDto>('get_commentary', { commentaryId }),
  createCommentary: (parentNoteId: string, kind: CommentaryKind, body: string) =>
    invoke<NoteDto>('create_commentary', { parentNoteId, kind, body }),
  updateCommentary: (commentary: NoteDto) =>
    invoke<NoteDto>('update_commentary', { commentary }),
  applyCommentary: (commentaryId: string, options?: ApplyCommentaryOptions) =>
    invoke<NoteDto>('apply_commentary', { commentaryId, options: options ?? null }),
  dismissCommentary: (commentaryId: string) =>
    invoke<NoteDto>('dismiss_commentary', { commentaryId }),
  pinCommentary: (commentaryId: string) =>
    invoke<NoteDto>('pin_commentary', { commentaryId }),

  allCategories: () => invoke<Category[]>('all_categories'),
  createCategory: (category: Category) => invoke<void>('create_category', { category }),
  deleteCategory: (name: string) => invoke<void>('delete_category', { name }),
  categoryEmbeddingStats: (name: string) => invoke<CategoryEmbeddingStats>('category_embedding_stats', { name }),

  // Search & embeddings
  search: (query: string, filter: SearchFilter) =>
    invoke<SearchResults>('search', { query, filter }),
  relatedNotes: (id: string) => invoke<RelatedNote[]>('related_notes', { id }),
  embeddingDiagnostics: () => invoke<EmbeddingDiagnostics>('embedding_diagnostics'),
  overlapCandidates: (id: string) => invoke<OverlapCandidate[]>('overlap_candidates', { id }),
  duplicateReviewQueue: () => invoke<DuplicateReviewPair[]>('duplicate_review_queue'),
  dismissDuplicatePair: (firstId: string, secondId: string) =>
    invoke<void>('dismiss_duplicate_pair', { firstId, secondId }),
  /** Appends "See also: [title](syllepsis://note/toId)" to `fromId` and returns the saved note. */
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
  llmStatus: () => invoke<LlmStatus>('llm_status'),
  llmRouteStatuses: () => invoke<LlmRouteStatus[]>('llm_route_statuses'),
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
  getLlmJob: (jobId: string) => invoke<QueuedLlmJobResult | null>('get_llm_job', { jobId }),
  dismissLlmJobResult: (jobId: string) =>
    invoke<void>('dismiss_llm_job_result', { jobId }),
  cancelLlmJob: (jobId: string) => invoke<QueuedLlmJobResult>('cancel_llm_job', { jobId }),
  builtinModelManifests: () => invoke<ModelManifest[]>('builtin_model_manifests'),
  builtinModelCacheStatuses: (verifyHashes = false) =>
    invoke<ModelCacheStatus[]>('builtin_model_cache_statuses', { verifyHashes }),
  downloadBuiltinModel: (modelId: string) =>
    invoke<ModelDownloadReport>('download_builtin_model', { modelId }),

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
  setLocationLookupEntry: (entry: LookupEntry) =>
    invoke<void>('set_location_lookup_entry', { entry }),
  resolveLocation: (token: string) => invoke<ResolvedLocation>('resolve_location', { token }),

  // Privacy & lifecycle (Phase 6)
  policyOverview: () => invoke<PolicyOverview>('policy_overview'),
  setNotePrivate: (id: string, isPrivate: boolean) =>
    invoke<NoteDto>('set_note_private', { id, private: isPrivate }),
  setNoteHidden: (id: string, hidden: boolean) =>
    invoke<NoteDto>('set_note_hidden', { id, hidden }),
  setNoteExcludeFromSearch: (id: string, exclude: boolean) =>
    invoke<NoteDto>('set_note_exclude_from_search', { id, exclude }),
  setNoteExcludeFromPublish: (id: string, exclude: boolean) =>
    invoke<NoteDto>('set_note_exclude_from_publish', { id, exclude }),
  setNoteArchived: (id: string, archived: boolean) =>
    invoke<NoteDto>('set_note_archived', { id, archived }),
  setNoteLock: (id: string, mode: LockMode) => invoke<NoteDto>('set_note_lock', { id, mode }),
  cancelNoteUnlockRequest: (id: string) => invoke<NoteDto>('cancel_note_unlock_request', { id }),
  noteUnlockEffectiveAt: (id: string) =>
    invoke<string | null>('note_unlock_effective_at', { id }),
  setCategoryPrivate: (name: string, isPrivate: boolean) =>
    invoke<void>('set_category_private', { name, private: isPrivate }),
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
  setPinHint: (hint?: string | null) => invoke<PinLockStatus>('set_pin_hint', { hint: hint ?? null }),
  setNotePinLocked: (id: string, locked: boolean) =>
    invoke<NoteDto>('set_note_pin_locked', { id, locked }),

  // Knowledge packs (Phase 6)
  exportPack: (spec: ExportSpec, path: string) =>
    invoke<ExportPackResult>('export_pack', { spec, path }),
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
  listImportLlmJobs: () => invoke<ImportLlmJobResult[]>('list_import_llm_jobs'),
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
  gitInit: () => invoke<GitCommandReport>('git_init'),
  gitStageCommit: (selectedPaths: string[], message: string) =>
    invoke<GitCommandReport>('git_stage_commit', { selectedPaths, message }),
  gitPush: () => invoke<GitCommandReport>('git_push'),
  gitPull: () => invoke<GitCommandReport>('git_pull'),
  startFileWatch: () => invoke<void>('start_file_watch'),
  stopFileWatch: () => invoke<void>('stop_file_watch'),
  syncActivity: () => invoke<SyncActivityEvent[]>('sync_activity'),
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
    invoke<CloudSyncProviderStatus>('disconnect_cloud_sync_provider', { provider }),
  activateCloudSyncProvider: (provider: string) =>
    invoke<CloudSyncProviderStatus>('activate_cloud_sync_provider', { provider }),
  listCloudBooks: (provider: string) =>
    invoke<CloudBookListing>('list_cloud_books', { provider }),
  uploadBookToCloud: (provider: string) =>
    invoke<SyncReport>('upload_book_to_cloud', { provider }),
  // Fire-and-forget: the sync runs off the IPC worker and reports back via the
  // `cloud-sync-finished` event (see CloudSyncFinished).
  syncManagedCloudNow: (provider: string) =>
    invoke<void>('sync_managed_cloud_now', { provider }),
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
};
