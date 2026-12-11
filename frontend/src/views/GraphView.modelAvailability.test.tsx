import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { GraphView } from './GraphView';
import type { GraphAnalysisResult, LocalModelAvailability } from '../types';

const apiMocks = vi.hoisted(() => ({
  getBookConfig: vi.fn(),
  localModelAvailability: vi.fn(),
  graphAnalysis: vi.fn(),
  downloadBuiltinModel: vi.fn(),
}));

vi.mock('../lib/api', () => ({ api: apiMocks }));
// The canvases draw with browser APIs jsdom lacks; this test is about the header only.
vi.mock('./GraphCanvas', () => ({ GraphCanvas: () => null }));
vi.mock('./TimelineCanvas', () => ({ TimelineCanvas: () => null }));
vi.mock('./KanbanBoard', () => ({ KanbanBoard: () => null }));
vi.mock('./GraphControls', () => ({ GraphControls: () => null }));

const EMBEDDING_MODEL_ID = 'test-embedding-model';

function availability(overrides: { onnxCompiled?: boolean; meetsRamRequirement?: boolean }): LocalModelAvailability {
  return {
    device_total_ram_mb: 2048,
    onnx_compiled: overrides.onnxCompiled ?? true,
    models: [{
      model_id: EMBEDDING_MODEL_ID,
      display_name: 'Test embedder',
      kind: 'embedding',
      min_ram_mb: 2560,
      meets_ram_requirement: overrides.meetsRamRequirement ?? true,
      memory_tier: (overrides.meetsRamRequirement ?? true) ? 'full' : 'unsupported',
    }],
  };
}

// A non-semantic (category fallback) layout: the header offers "Prepare embeddings".
const categoryFallbackResult = {
  mode: 'pillars',
  nodes: [{ id: 'note-a-01kxzaym279kkvscwgv6z40epn', title: 'A' }],
  clusters: [],
  semantic_edges: [],
  prior_edges: [],
  provider: { id: 'category-fallback', semantic: false },
  summary: {
    note_count: 1, embedded_note_count: 0, cluster_count: 0, outlier_count: 0,
    no_signal_count: 1, semantic_edge_candidate_count: 0,
  },
} as unknown as GraphAnalysisResult;

describe('GraphView embedding model availability', () => {
  beforeEach(() => {
    apiMocks.getBookConfig.mockResolvedValue({ embedding: { model_id: EMBEDDING_MODEL_ID } });
    apiMocks.graphAnalysis.mockResolvedValue(categoryFallbackResult);
  });

  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it('offers Prepare embeddings when the model can run here', async () => {
    apiMocks.localModelAvailability.mockResolvedValue(availability({}));
    render(<GraphView />);
    expect(await screen.findByRole('button', { name: 'Prepare embeddings' })).toBeTruthy();
  });

  it('says why instead of offering a download that can only fail on a small device', async () => {
    apiMocks.localModelAvailability.mockResolvedValue(availability({ meetsRamRequirement: false }));
    render(<GraphView />);
    expect(await screen.findByText(/not available on this device \(needs 2\.5 gb ram\)/i)).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Prepare embeddings' })).toBeNull();
  });

  it('says the model is not in this build when there is no local runtime (Android)', async () => {
    apiMocks.localModelAvailability.mockResolvedValue(availability({ onnxCompiled: false }));
    render(<GraphView />);
    expect(await screen.findByText(/not included in this build/i)).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Prepare embeddings' })).toBeNull();
  });
});
