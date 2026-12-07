import { describe, expect, it } from 'vitest';
import { llmRouteSummary, PICK_CLOUD_PROVIDER_HINT } from './llmRouteSummary';
import type { LlmRouteStatus, LocalModelAvailability } from '../types';

const localRoute = (available: boolean) =>
  ({ task: 'summarize', provider: 'local', model: 'gemma-4-e2b', execution_mode: 'local', available }) as LlmRouteStatus;

const availability = (onnxCompiled: boolean, meetsRamRequirement: boolean): LocalModelAvailability => ({
  device_total_ram_mb: 3780,
  onnx_compiled: onnxCompiled,
  models: [{ model_id: 'gemma-4-e2b', display_name: 'Gemma', kind: 'llm', min_ram_mb: 5120, meets_ram_requirement: meetsRamRequirement }],
});

describe('llmRouteSummary', () => {
  it('reports a ready route plainly', () => {
    expect(llmRouteSummary(localRoute(true), availability(true, true))).toBe('local route · available');
  });

  it('explains a local model missing from the build and points at cloud providers', () => {
    expect(llmRouteSummary(localRoute(false), availability(false, false)))
      .toBe(`Local model: Not included in this build. ${PICK_CLOUD_PROVIDER_HINT}`);
  });

  it('explains a device below the RAM floor', () => {
    expect(llmRouteSummary(localRoute(false), availability(true, false)))
      .toContain('Not available on this device (needs 5 GB RAM)');
  });

  it('says the model is not downloaded when it could run here', () => {
    expect(llmRouteSummary(localRoute(false), availability(true, true))).toContain('not downloaded yet');
  });
});
