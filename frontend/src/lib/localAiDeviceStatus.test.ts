import { describe, expect, it } from 'vitest';
import type { LocalAiStatus } from '../types';
import {
  chargingRequiredByDevice, describeDeviceTier, describeModelProvisioning, describeWorkerState,
  deviceManagesModelDownload,
} from './localAiDeviceStatus';

const MEBIBYTE = 1024 * 1024;

function constrainedPhoneStatus(overrides: Partial<LocalAiStatus> = {}): LocalAiStatus {
  return {
    worker: {
      current_job: null,
      pending_llm_jobs: 0,
      pending_query_jobs: 0,
      pending_note_jobs: 3,
      blocked_note_jobs: 3,
      note_block_reason: 'waiting for a charger',
      conditions: {
        power_source: 'battery',
        unmetered_network: true,
        available_memory_mb: 1200,
        power_save_mode: false,
        thermal_status: 0,
      },
      runtime_profile: {
        tier: 'constrained',
        require_charging: true,
        idle_unload_seconds_cap: 0,
        query_idle_unload_seconds_cap: 60,
        min_available_memory_mb_before_load: 1000,
        pause_while_app_hidden: true,
        embeds_images: false,
        full_note_max_tokens: 2048,
      },
      policy: {
        generate_note_embeddings: true,
        pause_note_embeddings_on_battery: true,
        note_embedding_debounce_seconds: 5,
        first_embedding_debounce_seconds: 3,
        model_idle_unload_seconds: 300,
        auto_download_embedding_model: true,
      },
      embedding_model_loaded: false,
      waiting_for_free_memory: false,
      recent_failures: [],
    },
    embedding_coverage: {
      total_notes: 3,
      fresh_notes: 0,
      stale_notes: 3,
      missing_notes: 0,
      incompatible_notes: 0,
      blocked_notes: 3,
      awaiting_other_device_notes: 0,
    },
    embedding_model_id: 'embeddinggemma-2',
    embedding_model_cached: true,
    model_availability: {
      device_total_ram_mb: 3789,
      onnx_compiled: true,
      models: [{
        model_id: 'embeddinggemma-2',
        display_name: 'EmbeddingGemma 2',
        kind: 'embedding',
        min_ram_mb: 2560,
        meets_ram_requirement: true,
        memory_tier: 'constrained',
      }],
    },
    model_provisioning: { state: 'installed' },
    ...overrides,
  };
}

describe('localAiDeviceStatus', () => {
  it('names every limit a constrained phone runs under', () => {
    expect(describeDeviceTier(constrainedPhoneStatus())).toEqual({
      label: 'Limited',
      reason: '3.7 GB RAM: text only, while charging, while the app is open',
    });
    expect(chargingRequiredByDevice(constrainedPhoneStatus())).toBe(true);
  });

  it('says why a device below the floor cannot run the model', () => {
    const status = constrainedPhoneStatus();
    status.worker.runtime_profile.tier = 'unsupported';
    status.model_availability.device_total_ram_mb = 2048;
    expect(describeDeviceTier(status)).toEqual({ label: 'Not available', reason: '2.0 GB RAM (needs 2.5 GB)' });
  });

  it('reports the charger wait, then low memory, then the loaded state', () => {
    const status = constrainedPhoneStatus();
    expect(describeWorkerState(status)).toBe('waiting for a charger');
    status.worker.waiting_for_free_memory = true;
    expect(describeWorkerState(status)).toBe('Waiting for free memory');
    status.worker.waiting_for_free_memory = false;
    status.worker.note_block_reason = null;
    status.worker.pending_note_jobs = 0;
    expect(describeWorkerState(status)).toBe('Idle, model unloaded');
  });

  it('shows download progress in whole percent and megabytes', () => {
    const status = constrainedPhoneStatus({
      embedding_model_cached: false,
      model_provisioning: {
        state: 'downloading', file_name: 'model.onnx_data', bytes_done: 157 * MEBIBYTE, bytes_total: 314 * MEBIBYTE,
      },
    });
    expect(describeModelProvisioning(status)).toBe('Downloading model.onnx_data: 50% (157 of 314 MB)');
    expect(describeWorkerState(status)).toBe('Downloading the model');
  });

  it('treats desktop as managing no download', () => {
    const status = constrainedPhoneStatus({ model_provisioning: { state: 'not_applicable' } });
    expect(deviceManagesModelDownload(status)).toBe(false);
    expect(describeModelProvisioning(status)).toBeNull();
    expect(chargingRequiredByDevice(null)).toBe(false);
  });
});
