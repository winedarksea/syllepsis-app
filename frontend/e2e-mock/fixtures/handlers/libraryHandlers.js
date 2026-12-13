// Book picker, app shell and device-level commands: everything that is not about one note.
import { buildMockBookConfig } from './bookConfig.js';

const PIN_IDLE_RELOCK_MINUTES = 15;
const DEVICE_TOTAL_RAM_MEGABYTES = 16000;

export function libraryHandlers(state) {
  return {
    list_tracked_books: () => state.trackedBooks(),
    platform_books_folder: null,
    'plugin:updater|check': null,
    open_book: ({ path }) => state.openBookAt(path),
    get_book_config: () => buildMockBookConfig(state.book().info.book_id),
    get_book_cover: null,
    get_build_info: { version: '0.0.0-e2e-mock', build_date: '2026-12-12' },
    git_status: () => ({
      available: true, version: '2.47', is_repository: state.book().tracked.git.is_repository,
      branch: state.book().tracked.git.branch, changed_files: [], error: null,
    }),
    get_pin_lock_status: {
      configured: false, hint: null, unlocked: true, idle_relock_minutes: PIN_IDLE_RELOCK_MINUTES,
      remembered_key_available: false, notes_recovered_from_stale_base: [],
    },
    get_local_ai_device_policy: {
      generate_note_embeddings: true, pause_note_embeddings_on_battery: false,
      note_embedding_debounce_seconds: 60, first_embedding_debounce_seconds: 3,
      model_idle_unload_seconds: 600, auto_download_embedding_model: true,
    },
    local_model_availability: { device_total_ram_mb: DEVICE_TOTAL_RAM_MEGABYTES, onnx_compiled: true, models: [] },
    cloud_sync_provider_statuses: [],
    pending_mass_deletion_refusals: [],
    note_load_issues: [],
    list_llm_jobs: [],
    list_plugins: [],
    cloud_llm_provider_descriptors: [],
    builtin_model_manifests: [],
    llm_route_statuses: [],
    search_api_status: null,
    local_ai_status: null,
    list_style_cards: [],
    list_worlds: [],
    record_note_open: null,
    note_editing_started: null,
    note_editing_finished: null,
  };
}
