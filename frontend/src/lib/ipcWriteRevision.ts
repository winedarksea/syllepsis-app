// Counts IPC commands that may have changed the book, so a list view held while the editor was
// open can tell whether it is still current without asking the backend. Any command not on the
// read-only list counts: a new command is treated as a write until someone lists it here, so the
// mistake a stale list could cost is a redundant refetch, never a missed change.
//
// Dependency-free on purpose: the invoke wrapper imports it.

const READ_ONLY_COMMANDS: ReadonlySet<string> = new Set([
  'all_categories', 'asset_data', 'book_order', 'book_stats', 'book_view', 'builtin_model_manifests',
  'category_embedding_stats', 'category_hidden_note_count', 'category_tagged_note_count',
  'check_text_import_duplicates', 'chunk_text_import_for_llm', 'cloud_llm_provider_descriptors',
  'cloud_sync_provider_descriptors', 'cloud_sync_provider_statuses', 'compare_text_wording', 'completion_log', 'duplicate_review_queue',
  'embedding_diagnostics', 'export_html', 'export_logs', 'export_markdown_to_file', 'export_pack',
  'get_book_config', 'get_book_cover', 'get_build_info', 'get_import_llm_job', 'get_local_ai_device_policy',
  'get_merge_unify_job', 'get_note', 'get_pin_lock_status', 'git_status', 'graph_analysis', 'import_batches',
  'list_all_llm_jobs', 'list_cloud_books', 'list_cloud_llm_provider_models', 'list_commentary',
  'list_llm_jobs', 'list_note_titles', 'list_notes', 'list_open_questions', 'list_plugins', 'list_style_cards',
  'list_tracked_books', 'list_worlds', 'llm_default_prompts', 'llm_route_statuses', 'local_ai_status',
  'local_model_availability', 'location_lookup', 'note_checklist',
  // Expedites an embed and nudges a debounced sync; any change a sync pulls arrives as an
  // external-change event.
  'note_editing_finished',
  'note_embedding_details', 'note_load_issues', 'note_neighbors', 'note_sync_activity',
  'note_unlock_effective_at', 'notebox_badges', 'notebox_often_opened', 'notebox_orphans', 'operational_activity_summary', 'overlap_candidates',
  'pending_mass_deletion_refusals', 'placement_suggestions', 'placement_targets',
  'platform_books_folder', 'policy_overview', 'prepare_merge', 'preview_note_placement',
  'preview_note_removal', 'preview_pack', 'preview_pack_export', 'preview_plugin_import', 'preview_text_import',
  // The recovery copy of a paste is device-local app data, not part of the book.
  'read_import_recovery_copy', 'save_import_recovery_copy', 'delete_import_recovery_copy',
  'read_drawing_svg', 'read_pack_manifest', 'read_table_data', 'read_text_import_file',
  // Writes only the device-local open history (app data dir), never the book; counting it would
  // make every note open refetch the held list views.
  'record_note_open',
  'related_notes', 'render_note_markdown', 'resolve_note_link', 'run_render_plugin', 'search',
  'search_across_books', 'search_api_status', 'sidebar_summary', 'suggest_text_import_categories', 'task_list',
  'test_cloud_llm_provider_connection', 'unsorted_notes', 'world_backdrop', 'world_deletion_impact',
  'world_overlay',
]);

let possibleWriteRevision = 0;

/** Called by the invoke wrapper for every command, before it runs. */
export function recordInvokedCommand(cmd: string) {
  if (!READ_ONLY_COMMANDS.has(cmd)) possibleWriteRevision += 1;
}

/** Changes whenever a command that may write was invoked. */
export function currentPossibleWriteRevision(): number {
  return possibleWriteRevision;
}

/** For a backend-initiated change the frontend hears about by event (an applied AI result). */
export function recordBackendNoteChange() {
  possibleWriteRevision += 1;
}
