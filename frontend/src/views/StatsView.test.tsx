import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { StatsView } from './StatsView';
import { BLOCKED_BY_MODEL_DOWNLOAD_REASON } from './stats/LocalAiSection';
import type { BookStats, LocalAiDevicePolicy, LocalAiStatus, LocalModelAvailability } from '../types';
import { taskEntry } from './tasks/taskTestFixtures';

const apiMocks = vi.hoisted(() => ({
  bookStats: vi.fn(),
  localAiStatus: vi.fn(),
  getLocalAiDevicePolicy: vi.fn(),
  operationalActivitySummary: vi.fn(),
  downloadBuiltinModel: vi.fn(),
  enqueueAllStaleEmbeddings: vi.fn(),
  updateLocalAiDevicePolicy: vi.fn(),
  taskList: vi.fn(),
}));

vi.mock('../lib/api', () => ({
  api: apiMocks,
}));

const devicePolicy: LocalAiDevicePolicy = {
  generate_note_embeddings: true,
  pause_note_embeddings_on_battery: true,
  note_embedding_debounce_seconds: 5,
  first_embedding_debounce_seconds: 3,
  model_idle_unload_seconds: 300,
  auto_download_embedding_model: true,
};

const EMBEDDING_MODEL_MIN_RAM_MB = 2560;

function modelAvailability(
  overrides: { onnxCompiled?: boolean; meetsRamRequirement?: boolean } = {},
): LocalModelAvailability {
  return {
    device_total_ram_mb: 2048,
    onnx_compiled: overrides.onnxCompiled ?? true,
    models: [{
      model_id: 'test-embedding-model',
      display_name: 'Test embedder',
      kind: 'embedding',
      min_ram_mb: EMBEDDING_MODEL_MIN_RAM_MB,
      meets_ram_requirement: overrides.meetsRamRequirement ?? true,
      memory_tier: (overrides.meetsRamRequirement ?? true) ? 'full' : 'unsupported',
    }],
  };
}

function localAiStatus(
  modelCached: boolean,
  availability: LocalModelAvailability = modelAvailability(),
): LocalAiStatus {
  return {
    worker: {
      current_job: null,
      pending_llm_jobs: 0,
      pending_query_jobs: 0,
      pending_note_jobs: 0,
      blocked_note_jobs: 0,
      note_block_reason: null,
      conditions: {
        power_source: 'ac',
        unmetered_network: null,
        available_memory_mb: 4096,
        power_save_mode: null,
        thermal_status: null,
      },
      runtime_profile: {
        tier: 'full',
        require_charging: false,
        idle_unload_seconds_cap: null,
        query_idle_unload_seconds_cap: null,
        min_available_memory_mb_before_load: null,
        pause_while_app_hidden: false,
        embeds_images: true,
        full_note_max_tokens: null,
      },
      policy: devicePolicy,
      embedding_model_loaded: false,
      waiting_for_free_memory: false,
      recent_failures: [],
    },
    embedding_coverage: {
      total_notes: 0,
      fresh_notes: 0,
      stale_notes: 0,
      missing_notes: 0,
      incompatible_notes: 0,
      blocked_notes: 0,
      awaiting_other_device_notes: 0,
    },
    embedding_model_id: 'test-embedding-model',
    embedding_model_cached: modelCached,
    model_availability: availability,
    model_provisioning: { state: 'not_applicable' },
  };
}

beforeEach(() => {
  // Only the Local AI tab is exercised here, so the Overview payload can stay empty.
  apiMocks.bookStats.mockResolvedValue({} as BookStats);
  apiMocks.getLocalAiDevicePolicy.mockResolvedValue(devicePolicy);
  apiMocks.taskList.mockResolvedValue([]);
});

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

async function openLocalAiTab(modelCached: boolean, availability?: LocalModelAvailability) {
  apiMocks.localAiStatus.mockResolvedValue(localAiStatus(modelCached, availability));
  render(<StatsView />);
  fireEvent.click(screen.getByRole('button', { name: 'Local AI' }));
  return screen.findByRole('button', {
    name: modelCached ? 'Queue stale embeddings' : 'Download model and resume',
  });
}

describe('StatsView Local AI action', () => {
  it('shows the error when downloading the model fails', async () => {
    apiMocks.downloadBuiltinModel.mockRejectedValue(new Error('network unreachable'));

    fireEvent.click(await openLocalAiTab(false));

    expect((await screen.findByRole('alert')).textContent).toContain('network unreachable');
    expect(apiMocks.enqueueAllStaleEmbeddings).not.toHaveBeenCalled();
    expect((screen.getByRole('button', { name: 'Download model and resume' }) as HTMLButtonElement).disabled).toBe(false);
  });

  it('shows the error when queueing stale embeddings fails', async () => {
    apiMocks.enqueueAllStaleEmbeddings.mockRejectedValue(new Error('queue locked'));

    fireEvent.click(await openLocalAiTab(true));

    expect((await screen.findByRole('alert')).textContent).toContain('queue locked');
    expect((screen.getByRole('button', { name: 'Queue stale embeddings' }) as HTMLButtonElement).disabled).toBe(false);
  });

  it('disables the download and names the RAM floor on a device that cannot hold the model', async () => {
    const button = await openLocalAiTab(false, modelAvailability({ meetsRamRequirement: false }));

    expect((button as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByText(/Not available on this device \(needs 2\.5 GB RAM\)/)).toBeTruthy();
    fireEvent.click(button);
    expect(apiMocks.downloadBuiltinModel).not.toHaveBeenCalled();
  });

  it('disables the download when the build has no local model runtime', async () => {
    const button = await openLocalAiTab(false, modelAvailability({ onnxCompiled: false }));

    expect((button as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByText(/Not included in this build/)).toBeTruthy();
  });
});

describe('StatsView Local AI block reason', () => {
  it('points at the download, not the raw model error, while the model downloads', async () => {
    const downloading = localAiStatus(false);
    downloading.worker.note_block_reason = 'model error: test-embedding-model not downloaded';
    downloading.model_provisioning = {
      state: 'downloading', file_name: 'model.onnx', bytes_done: 50 * 1024 * 1024, bytes_total: 100 * 1024 * 1024,
    };
    apiMocks.localAiStatus.mockResolvedValue(downloading);
    render(<StatsView />);
    fireEvent.click(screen.getByRole('button', { name: 'Local AI' }));

    const blockReasonRow = (await screen.findByText('Block reason')).closest('.stats-summary-row');
    expect(blockReasonRow?.textContent).toContain(BLOCKED_BY_MODEL_DOWNLOAD_REASON);
    const downloadRow = screen.getByText('Model download').closest('.stats-summary-row');
    expect(downloadRow?.textContent).toContain('Downloading model.onnx: 50% (50 of 100 MB)');
    expect(screen.queryByText(/model error/)).toBeNull();
  });
});

describe('StatsView device policy toggles', () => {
  it('reverts the checkbox and shows the error when saving the policy fails', async () => {
    apiMocks.updateLocalAiDevicePolicy.mockRejectedValue(new Error('disk full'));
    await openLocalAiTab(true);

    const embeddingsBox = screen.getByRole('checkbox', { name: 'Generate note embeddings on this device' }) as HTMLInputElement;
    fireEvent.click(embeddingsBox);

    expect((await screen.findByRole('alert')).textContent).toContain('disk full');
    expect(apiMocks.updateLocalAiDevicePolicy).toHaveBeenCalledWith(
      expect.objectContaining({ generate_note_embeddings: false }),
    );
    expect((screen.getByRole('checkbox', { name: 'Generate note embeddings on this device' }) as HTMLInputElement).checked).toBe(true);
  });

  it('after a failed save, shows the policy the backend actually saved, not a local guess', async () => {
    apiMocks.updateLocalAiDevicePolicy.mockRejectedValue(new Error('disk full'));
    await openLocalAiTab(true);
    // A concurrent save of the battery toggle landed on disk before this one failed.
    apiMocks.getLocalAiDevicePolicy.mockResolvedValue({ ...devicePolicy, pause_note_embeddings_on_battery: false });

    fireEvent.click(screen.getByRole('checkbox', { name: 'Generate note embeddings on this device' }));

    expect((await screen.findByRole('alert')).textContent).toContain('disk full');
    await waitFor(() => {
      expect((screen.getByRole('checkbox', { name: 'Pause embedding generation on battery' }) as HTMLInputElement).checked).toBe(false);
    });
    expect((screen.getByRole('checkbox', { name: 'Generate note embeddings on this device' }) as HTMLInputElement).checked).toBe(true);
  });
});

describe('StatsView overview wording', () => {
  it('names book membership as In book / Not in book', async () => {
    apiMocks.bookStats.mockResolvedValue({ total_notes: 4, sorted_notes: 3, unsorted_notes: 1 } as BookStats);
    render(<StatsView />);

    expect(await screen.findByText('In book')).toBeTruthy();
    expect(screen.getByText('Not in book')).toBeTruthy();
    expect(screen.queryByText(/^(Sorted|Unsorted)$/)).toBeNull();
  });
});

const PAST_DUE_DATE = '2000-01-01';

describe('StatsView progress figures', () => {
  const progressTile = (key: string) => document.querySelector(`[data-stat-tile="${key}"]`)?.textContent ?? '';

  it('leads with in book %, categorized % and open tasks from the Tasks list', async () => {
    apiMocks.bookStats.mockResolvedValue({
      // book_stats also counts hidden/locked notes as overdue; the tile must ignore it.
      total_notes: 10, sorted_notes: 4, unsorted_notes: 6, uncategorized_notes: 1, overdue_tasks: 4,
    } as BookStats);
    apiMocks.taskList.mockResolvedValue([
      taskEntry('open', { status: 'open', due: PAST_DUE_DATE }),
      taskEntry('active', { status: 'active' }),
      taskEntry('done', { status: 'done', due: PAST_DUE_DATE }),
      taskEntry('cancelled', { status: 'cancelled' }),
    ]);
    render(<StatsView />);

    const progress = await screen.findByRole('group', { name: 'Book progress' });
    await waitFor(() => expect(progressTile('open-tasks')).toContain('2Open tasks'));
    expect(progress.querySelectorAll('[data-stat-tile]')).toHaveLength(3);
    expect(progressTile('in-book')).toContain('40%');
    expect(progressTile('categorized')).toContain('90%');
    expect(progressTile('open-tasks')).toContain('1 overdue');
    expect(apiMocks.taskList).toHaveBeenCalledWith(expect.any(String), 'tasks');
  });

  it('keeps the other figures when the task list cannot be read', async () => {
    apiMocks.bookStats.mockResolvedValue({ total_notes: 2, sorted_notes: 2, unsorted_notes: 0, uncategorized_notes: 0 } as BookStats);
    apiMocks.taskList.mockRejectedValue(new Error('locked'));
    render(<StatsView />);

    await waitFor(() => expect(progressTile('open-tasks')).toContain('Could not read the task list'));
    expect(progressTile('in-book')).toContain('100%');
  });

  it('reads the task list only while Overview shows the progress row', async () => {
    apiMocks.bookStats.mockResolvedValue({ total_notes: 1, sorted_notes: 1, unsorted_notes: 0, uncategorized_notes: 0 } as BookStats);
    apiMocks.taskList.mockResolvedValue([]);
    apiMocks.operationalActivitySummary.mockReturnValue(new Promise(() => {}));
    render(<StatsView />);
    await waitFor(() => expect(apiMocks.taskList).toHaveBeenCalledTimes(1));

    fireEvent.click(screen.getByRole('button', { name: 'Activity & Sync' }));
    fireEvent.click(screen.getByRole('button', { name: 'Refresh' }));
    await waitFor(() => expect(apiMocks.bookStats).toHaveBeenCalledTimes(2));
    expect(apiMocks.taskList).toHaveBeenCalledTimes(1);

    // The Refresh marked the count stale, so showing Overview again re-reads it once.
    fireEvent.click(screen.getByRole('button', { name: 'Overview' }));
    await waitFor(() => expect(apiMocks.taskList).toHaveBeenCalledTimes(2));
  });
});
