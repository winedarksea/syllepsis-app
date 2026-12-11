import { describe, expect, it } from 'vitest';
import { llmRouteSummary, PICK_CLOUD_PROVIDER_HINT } from './llmRouteSummary';
import type { LlmRouteStatus, LocalModelAvailability } from '../types';

const localRoute = (available: boolean) =>
  ({ task: 'summarize', provider: 'local', model: 'gemma-4-e2b', execution_mode: 'local', available }) as LlmRouteStatus;

const availability = (onnxCompiled: boolean, meetsRamRequirement: boolean): LocalModelAvailability => ({
  device_total_ram_mb: 3780,
  onnx_compiled: onnxCompiled,
  models: [{ model_id: 'gemma-4-e2b', display_name: 'Gemma', kind: 'llm', min_ram_mb: 5120, meets_ram_requirement: meetsRamRequirement, memory_tier: meetsRamRequirement ? 'full' : 'unsupported' }],
});

describe('llmRouteSummary', () => {
  it('reports a ready route plainly', () => {
    expect(llmRouteSummary(localRoute(true), availability(true, true)))
      .toEqual({ message: 'Local model ready.', warning: false, blocksQueue: false });
  });

  it('explains a local model missing from the build and points at cloud providers', () => {
    const route: LlmRouteStatus = { ...localRoute(false), execution_mode: 'unavailable' };
    expect(llmRouteSummary(route, availability(false, false))).toEqual({
      message: `Local model: Not included in this build. ${PICK_CLOUD_PROVIDER_HINT}`,
      warning: true,
      blocksQueue: true,
    });
  });

  it('explains a device below the RAM floor', () => {
    expect(llmRouteSummary(localRoute(false), availability(true, false)).message)
      .toContain('Not available on this device (needs 5 GB RAM)');
  });

  it('says the model is not downloaded when it could run here', () => {
    expect(llmRouteSummary(localRoute(false), availability(true, true)).message).toContain('not downloaded yet');
  });

  it('explains a missing route', () => {
    expect(llmRouteSummary(null, null).message).toContain('No AI configuration was found');
  });

  it('explains what to do when the default non-local provider is unavailable', () => {
    const cloudRoute = {
      task: 'summarize', provider: 'openai_compatible', model: 'gpt-test',
      execution_mode: 'cloud', available: false,
    } as LlmRouteStatus;
    expect(llmRouteSummary(cloudRoute, null).message).toContain('cloud provider needs setup');
  });

  it('allows a cloud override when local AI is unavailable and the book has AI enabled', () => {
    const cloudOverride = { provider: 'openai_compatible', model: 'custom-model' };
    expect(llmRouteSummary(localRoute(false), availability(false, false), cloudOverride).blocksQueue).toBe(false);

    const disabledRoute: LlmRouteStatus = { ...localRoute(false), execution_mode: 'disabled' };
    expect(llmRouteSummary(disabledRoute, null, cloudOverride)).toMatchObject({
      message: expect.stringContaining('AI features are off for this book'),
      blocksQueue: true,
    });
  });

  it('blocks a local override when the build cannot run it', () => {
    const cloudRoute: LlmRouteStatus = { ...localRoute(true), provider: 'openai', execution_mode: 'cloud' };
    expect(llmRouteSummary(cloudRoute, availability(false, false), localRoute(true))).toMatchObject({
      message: expect.stringContaining('Not included in this build'),
      blocksQueue: true,
    });
  });
});
