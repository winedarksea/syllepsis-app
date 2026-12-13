import { beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { LlmDefaultsPanel } from './SettingsView';
import type { BookConfig, LlmConfig, LocalModelAvailability } from '../types';

const mocks = vi.hoisted(() => ({
  listCloudLlmProviderModels: vi.fn(async () => [{ id: 'gpt-5.4-mini' }]),
  updateLlmConfig: vi.fn(async (llm: LlmConfig) => ({ llm })),
}));

vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn() }));
vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: vi.fn() }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn() }));

vi.mock('../lib/api', () => ({
  api: {
    listCloudLlmProviderModels: mocks.listCloudLlmProviderModels,
    updateLlmConfig: mocks.updateLlmConfig,
  },
}));

const localRef = { provider: 'local', model: 'gemma-4-e2b' };

function config(): BookConfig {
  return {
    config_revision: 'rev-1',
    book_id: 'book-1',
    config_file_error: null,
    // Sections the LLM panel never reads.
    ...({} as Pick<BookConfig, 'graph' | 'book_render' | 'merge' | 'import_duplicates' | 'notebox_badges'>),
    markdown: { dialect_version: '1' },
    summary: { max_chars: 400, max_fraction_of_body: 0.2 },
    cleanup: { default_vanish_days: 30, deletion_delay_days: 30, todo_archive_days: 30 },
    privacy: { unlock_delay_hours: 24, confirmation_delay_hours: 24, pin_idle_relock_minutes: 15 },
    embedding: {
      chunk_token_limit: 512,
      chunk_overlap_tokens: 64,
      dimensions: 768,
      model_id: 'embeddinggemma-2',
      matryoshka_dims: null,
      max_document_tokens: 2048,
      passages: {
        min_passage_words: 25,
        max_passage_words: 220,
        max_passages_per_note: 64,
        passage_batch_size: 8,
      },
      images: { enabled: true, soft_token_budget: 280, max_decoded_megapixels: 40 },
    },
    search: {
      rrf_k: 60,
      rrf_vector_weight: 2,
      category_upweight: 1,
      bm25_k1: 1.2,
      bm25_b: 0.75,
      result_limit: 20,
      related_limit: 8,
      duplicate_similarity: 0.95,
      blind_spot_similarity: 0.35,
      related_minimum_similarity: 0.3,
      max_passages_per_hit: 2,
    },
    llm: {
      enabled: true,
      provider: 'local',
      local_model: 'gemma-4-e2b',
      max_new_tokens: 512,
      auto_accept: false,
      routing: {
        summarize: localRef,
        fact_check: localRef,
        devils_advocate: localRef,
        grammar: localRef,
        category_suggest: localRef,
        rewrite: localRef,
        import_split: localRef,
      },
      category_reply_limits: { max_words_per_category: 4, max_chars_per_category: 40 },
      local_job_timeout_seconds: 600,
      unify_max_input_chars: 24000,
    },
    sync: {
      enabled: false,
      crdt_backend: 'loro',
      conflict_marker: 'conflict',
      external_edit_skew_secs: 2,
      author: '',
      mass_deletion_guard: { deletions_always_allowed_per_pass: 2, max_deletion_fraction_per_pass: 0.5 },
      external_change_watcher: { quiet_period_milliseconds: 300, maximum_batch_delay_milliseconds: 2000 },
      persistently_deferred_after_consecutive_passes: 3,
      folder_listing_racy_mtime_window_milliseconds: 2000,
      share_embeddings_via_cloud: true,
    },
    publish: {
      site_title: null,
      author: null,
      description: null,
      base_url: null,
      page_mode: 'per_chapter',
    },
    placement: {
      anchor_suggestion_limit: 3,
      minimum_anchor_similarity: 0.35,
      minimum_category_similarity: 0.35,
      suggestion_batch_note_limit: 100,
    },
    overlap: {
      passage_prefilter_dimensions: 64,
      passage_prefilter_similarity: 0.7,
      passage_match_similarity: 0.88,
      strong_passage_similarity: 0.95,
      minimum_containment: 0.5,
      mutual_containment: 0.8,
      shingle_words: 5,
      shingle_sample_modulus: 4,
      shingle_max_document_frequency: 25,
      minimum_sampled_shingles: 4,
      minimum_shared_shingles: 2,
      lsh_bands: 64,
      lsh_bits_per_band: 14,
      lsh_max_bucket_size: 256,
      linear_rescan_note_limit: 64,
      shingle_frequency_rescan_note_limit: 512,
      max_candidates_per_note: 10,
      max_matches_per_candidate: 16,
    },
  };
}

function renderPanel(panelConfig: BookConfig = config(), localModelAvailability: LocalModelAvailability | null = null) {
  return render(panelElement(panelConfig, localModelAvailability));
}

function panelElement(panelConfig: BookConfig, localModelAvailability: LocalModelAvailability | null = null) {
  return (
    <LlmDefaultsPanel
      config={panelConfig}
      localModelAvailability={localModelAvailability}
      providers={[
        {
          provider: 'openai_compatible',
          display_name: 'OpenAI-compatible',
          base_url_required: true,
        },
      ]}
      saveConfig={(_section, _draft, send) => send({ expectedBookId: panelConfig.book_id, expectedConfigRevision: panelConfig.config_revision })}
      onSaved={vi.fn()}
      onError={vi.fn()}
    />
  );
}

describe('LlmDefaultsPanel', () => {
  beforeEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it('says the bundled model is not available on a device below its RAM floor', () => {
    renderPanel(config(), {
      device_total_ram_mb: 3700,
      onnx_compiled: true,
      models: [{
        model_id: 'gemma-4-e2b',
        display_name: 'Gemma 4 E2B',
        kind: 'llm',
        min_ram_mb: 5120,
        meets_ram_requirement: false,
        memory_tier: 'unsupported',
      }],
    });

    expect(screen.getByRole('note').textContent).toBe('Not available on this device (needs 5 GB RAM)');
  });

  it('says the bundled model is not included in a build without the local runtime', () => {
    renderPanel(config(), { device_total_ram_mb: 16384, onnx_compiled: false, models: [] });

    expect(screen.getByRole('note').textContent).toBe('Not included in this build');
  });

  it('saves a selected cloud model to every route', async () => {
    renderPanel();

    fireEvent.change(screen.getAllByRole('combobox')[0], {
      target: { value: 'openai_compatible' },
    });
    await waitFor(() => expect(mocks.listCloudLlmProviderModels).toHaveBeenCalledWith('openai_compatible'));
    await screen.findByText('gpt-5.4-mini');
    fireEvent.change(screen.getAllByRole('combobox')[1], {
      target: { value: 'gpt-5.4-mini' },
    });
    fireEvent.click(screen.getByRole('button', { name: /^save$/i }));

    await waitFor(() => expect(mocks.updateLlmConfig).toHaveBeenCalledTimes(1));
    const saved = mocks.updateLlmConfig.mock.calls[0][0];
    expect(saved.provider).toBe('openai_compatible');
    expect(Object.values(saved.routing)).toEqual(
      Array(7).fill({ provider: 'openai_compatible', model: 'gpt-5.4-mini' }),
    );
  });

  it('saves a custom cloud model to every route', async () => {
    renderPanel();

    fireEvent.change(screen.getAllByRole('combobox')[0], {
      target: { value: 'openai_compatible' },
    });
    await waitFor(() => expect(screen.getAllByRole('combobox').length).toBeGreaterThan(1));
    await screen.findByText('Custom model...');
    fireEvent.change(screen.getAllByRole('combobox')[1], {
      target: { value: '__custom_model__' },
    });
    fireEvent.change(screen.getByPlaceholderText(/model name/i), {
      target: { value: 'gpt-5.4-lab' },
    });
    fireEvent.click(screen.getByRole('button', { name: /^save$/i }));

    await waitFor(() => expect(mocks.updateLlmConfig).toHaveBeenCalledTimes(1));
    const saved = mocks.updateLlmConfig.mock.calls[0][0];
    expect(Object.values(saved.routing)).toEqual(
      Array(7).fill({ provider: 'openai_compatible', model: 'gpt-5.4-lab' }),
    );
  });

  it('keeps an unsaved edit when a prompt save replaces the llm config', () => {
    const panelConfig = config();
    const { rerender } = renderPanel(panelConfig);
    const aiFeatures = screen.getAllByRole('switch')[0];
    fireEvent.click(aiFeatures);
    expect(aiFeatures.getAttribute('aria-checked')).toBe('false');

    // What the prompts panel's save hands back: a new llm object, the defaults unchanged.
    const afterPromptSave: BookConfig = {
      ...panelConfig,
      llm: { ...panelConfig.llm, prompt_overrides: { summarize: 'Be brief.' } },
    };
    rerender(panelElement(afterPromptSave));

    expect(screen.getAllByRole('switch')[0].getAttribute('aria-checked')).toBe('false');
  });

  it('keeps a hand-set unify route when saving', async () => {
    const unifyRef = { provider: 'anthropic', model: 'unify-model' };
    const panelConfig = config();
    panelConfig.llm.routing.unify = unifyRef;
    renderPanel(panelConfig);
    fireEvent.change(screen.getAllByRole('combobox')[0], {
      target: { value: 'openai_compatible' },
    });
    await screen.findByText('gpt-5.4-mini');
    fireEvent.change(screen.getAllByRole('combobox')[1], {
      target: { value: 'gpt-5.4-mini' },
    });

    fireEvent.click(screen.getByRole('button', { name: /^save$/i }));

    await waitFor(() => expect(mocks.updateLlmConfig).toHaveBeenCalledTimes(1));
    const saved = mocks.updateLlmConfig.mock.calls[0][0];
    // The form's provider goes to the slots it edits; the hand-set unify slot is kept.
    expect(saved.routing.unify).toEqual(unifyRef);
    expect(saved.routing.rewrite).toEqual({ provider: 'openai_compatible', model: 'gpt-5.4-mini' });
  });
});
