// The Stats "Local AI" tab: worker activity, embedding coverage, device policy toggles, and the
// download/queue action, which is disabled when the build or device cannot run the model.

import { useState } from 'react';
import { modelUnavailableReason } from '../../lib/modelAvailability';
import type { LocalAiDevicePolicy, LocalAiStatus } from '../../types';
import { SummaryRow } from './StatsSummaryRow';

function formatJobLabel(raw: string | null): string {
  if (!raw) return 'Idle';
  if (raw.startsWith('embedding:note:')) return 'Embedding a note';
  if (raw === 'embedding:search-query') return 'Running a search';
  if (raw.startsWith('llm:')) return 'Generating with the language model';
  return raw;
}

interface LocalAiSectionProps {
  localAi: LocalAiStatus;
  policy: LocalAiDevicePolicy | null;
  onTogglePolicy: (key: 'generate_note_embeddings' | 'pause_note_embeddings_on_battery', value: boolean) => void;
  onAction: () => Promise<void>;
}

export function LocalAiSection({ localAi, policy, onTogglePolicy, onAction }: LocalAiSectionProps) {
  const [busy, setBusy] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  const cov = localAi.embedding_coverage;
  const total = cov.total_notes || 1;
  // Disables the action outright: downloading or queueing would only fail on this build/device.
  const unavailableReason = modelUnavailableReason(localAi.model_availability, localAi.embedding_model_id);

  const segments = [
    { key: 'fresh', label: 'Fresh', count: cov.fresh_notes, color: 'var(--color-accent)' },
    { key: 'stale', label: 'Stale', count: cov.stale_notes, color: 'var(--color-secondary)' },
    { key: 'missing', label: 'Missing', count: cov.missing_notes, color: 'var(--color-text-tertiary)' },
    { key: 'incompatible', label: 'Incompatible', count: cov.incompatible_notes, color: 'var(--color-border)' },
    { key: 'blocked', label: 'Blocked', count: cov.blocked_notes, color: 'var(--color-error)' },
  ].filter((s) => s.count > 0);

  const friendlyJob = formatJobLabel(localAi.worker.current_job);
  const rawJob = localAi.worker.current_job ?? 'idle';
  const isIdle = !localAi.worker.current_job;

  return (
    <section className="stats-section">
      <h3 className="stats-section-title">Local AI</h3>

      <div className={`stats-job-banner${isIdle ? ' stats-job-banner-idle' : ''}`} title={rawJob}>
        <span className="stats-job-label">{friendlyJob}</span>
        <span className="stats-job-sub">
          {localAi.worker.power_source === 'battery' ? 'on battery' : 'on AC'}
        </span>
      </div>

      <div className="stats-cov-block">
        <div className="stats-cov-header">
          <span className="stats-section-sublabel">Embedding coverage</span>
          <span className="stats-cov-count">{cov.fresh_notes} / {cov.total_notes} fresh</span>
        </div>
        {cov.total_notes > 0 ? (
          <>
            <div className="stats-seg-bar">
              {segments.map((s) => (
                <div
                  key={s.key}
                  className="stats-seg-bar-segment"
                  style={{ width: `${(s.count / total) * 100}%`, background: s.color }}
                  title={`${s.label}: ${s.count}`}
                />
              ))}
            </div>
            <div className="stats-seg-legend">
              {segments.map((s) => (
                <span key={s.key} className="stats-seg-legend-item">
                  <span className="stats-seg-dot" style={{ background: s.color }} />
                  {s.label} ({s.count})
                </span>
              ))}
            </div>
          </>
        ) : (
          <p className="stats-hint">No notes in this book yet.</p>
        )}
      </div>

      <div className="stats-summary-panel">
        <SummaryRow
          label="Model"
          value={`${localAi.embedding_model_id} (${unavailableReason ?? (localAi.embedding_model_cached ? 'cached' : 'not downloaded')})`}
        />
        <SummaryRow
          label="Queued"
          value={`${localAi.worker.pending_note_jobs} note${localAi.worker.pending_note_jobs !== 1 ? 's' : ''}${localAi.worker.blocked_note_jobs > 0 ? ` (${localAi.worker.blocked_note_jobs} blocked)` : ''}`}
        />
        {(localAi.worker.pending_llm_jobs > 0 || localAi.worker.pending_query_jobs > 0) && (
          <SummaryRow
            label="Interactive queue"
            value={`${localAi.worker.pending_llm_jobs} LLM, ${localAi.worker.pending_query_jobs} search`}
          />
        )}
        {localAi.worker.note_block_reason && (
          <SummaryRow label="Block reason" value={localAi.worker.note_block_reason} />
        )}
        {localAi.worker.recent_failures[0] && (
          <SummaryRow label="Latest failure" value={localAi.worker.recent_failures[0].message} />
        )}
      </div>

      {policy && (
        <div className="stats-policy-block">
          <label className="stats-policy-toggle">
            <input
              type="checkbox"
              checked={policy.generate_note_embeddings}
              onChange={(e) => onTogglePolicy('generate_note_embeddings', e.target.checked)}
            />
            <span>Generate note embeddings on this device</span>
          </label>
          <label className="stats-policy-toggle">
            <input
              type="checkbox"
              checked={policy.pause_note_embeddings_on_battery}
              onChange={(e) => onTogglePolicy('pause_note_embeddings_on_battery', e.target.checked)}
            />
            <span>Pause embedding generation on battery</span>
          </label>
        </div>
      )}

      {actionError && <div className="stats-error" role="alert">{actionError}</div>}
      <button
        className="stats-refresh-btn"
        disabled={busy || unavailableReason !== null}
        title={unavailableReason ?? undefined}
        onClick={async () => {
          setBusy(true);
          setActionError(null);
          try { await onAction(); } catch (e) { setActionError(String(e)); } finally { setBusy(false); }
        }}
      >
        {localAi.embedding_model_cached ? 'Queue stale embeddings' : 'Download model and resume'}
      </button>
    </section>
  );
}
