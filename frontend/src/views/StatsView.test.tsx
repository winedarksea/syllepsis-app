import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { StatsView } from './StatsView';
import type { BookStats, LocalAiDevicePolicy, LocalAiStatus } from '../types';

const apiMocks = vi.hoisted(() => ({
  bookStats: vi.fn(),
  localAiStatus: vi.fn(),
  getLocalAiDevicePolicy: vi.fn(),
  operationalActivitySummary: vi.fn(),
  downloadBuiltinModel: vi.fn(),
  enqueueAllStaleEmbeddings: vi.fn(),
  updateLocalAiDevicePolicy: vi.fn(),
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
};

function localAiStatus(modelCached: boolean): LocalAiStatus {
  return {
    worker: {
      current_job: null,
      pending_llm_jobs: 0,
      pending_query_jobs: 0,
      pending_note_jobs: 0,
      blocked_note_jobs: 0,
      note_block_reason: null,
      power_source: 'ac',
      policy: devicePolicy,
      recent_failures: [],
    },
    embedding_coverage: {
      total_notes: 0,
      fresh_notes: 0,
      stale_notes: 0,
      missing_notes: 0,
      incompatible_notes: 0,
      blocked_notes: 0,
    },
    embedding_model_id: 'test-embedding-model',
    embedding_model_cached: modelCached,
  };
}

beforeEach(() => {
  // Only the Local AI tab is exercised here, so the Overview payload can stay empty.
  apiMocks.bookStats.mockResolvedValue({} as BookStats);
  apiMocks.getLocalAiDevicePolicy.mockResolvedValue(devicePolicy);
});

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

async function openLocalAiTab(modelCached: boolean) {
  apiMocks.localAiStatus.mockResolvedValue(localAiStatus(modelCached));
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
});
