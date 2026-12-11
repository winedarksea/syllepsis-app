import { describe, expect, it } from 'vitest';
import { MODEL_NOT_IN_BUILD_MESSAGE, modelUnavailableReason } from './modelAvailability';
import type { LocalModelAvailability } from '../types';

function availability(onnxCompiled: boolean, meetsRamRequirement: boolean, minRamMb = 5120): LocalModelAvailability {
  return {
    device_total_ram_mb: 3700,
    onnx_compiled: onnxCompiled,
    models: [{
      model_id: 'gemma-4-e2b',
      display_name: 'Gemma 4 E2B',
      kind: 'llm',
      min_ram_mb: minRamMb,
      meets_ram_requirement: meetsRamRequirement,
      memory_tier: (meetsRamRequirement) ? 'full' : 'unsupported',
    }],
  };
}

describe('modelUnavailableReason', () => {
  it('is null while availability is loading and when the model fits', () => {
    expect(modelUnavailableReason(null, 'gemma-4-e2b')).toBeNull();
    expect(modelUnavailableReason(availability(true, true), 'gemma-4-e2b')).toBeNull();
  });

  it('names the RAM floor in GB when the device is too small', () => {
    expect(modelUnavailableReason(availability(true, false), 'gemma-4-e2b'))
      .toBe('Not available on this device (needs 5 GB RAM)');
    expect(modelUnavailableReason(availability(true, false, 2560), 'gemma-4-e2b'))
      .toBe('Not available on this device (needs 2.5 GB RAM)');
  });

  it('reports a missing runtime ahead of low RAM', () => {
    expect(modelUnavailableReason(availability(false, false), 'gemma-4-e2b')).toBe(MODEL_NOT_IN_BUILD_MESSAGE);
  });
});
