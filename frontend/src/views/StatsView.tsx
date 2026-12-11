// Statistics & analytics dashboard: note counts, category usage, and other book health metrics.

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api } from '../lib/api';
import { PageHeader } from '../components/PageHeader';
import type { BookStats, LocalAiStatus, LocalAiDevicePolicy, OperationalActivitySummary } from '../types';
import { deviceManagesModelDownload } from '../lib/localAiDeviceStatus';
import { LocalAiSection } from './stats/LocalAiSection';
import { SummaryRow } from './stats/StatsSummaryRow';
import './StatsView.css';

// A phone's model download reports progress through the status; poll while it runs.
const LOCAL_AI_DOWNLOAD_POLL_MS = 3000;

type StatsTab = 'overview' | 'local-ai' | 'activity' | 'distribution';

const TAB_LABELS: Record<StatsTab, string> = {
  'overview': 'Overview',
  'local-ai': 'Local AI',
  'activity': 'Activity & Sync',
  'distribution': 'Distribution',
};

function StatCard({ label, value, sub }: { label: string; value: string | number; sub?: string }) {
  return (
    <div className="stats-card">
      <div className="stats-card-value">{value}</div>
      <div className="stats-card-label">{label}</div>
      {sub && <div className="stats-card-sub">{sub}</div>}
    </div>
  );
}

// Inline per-tab loading/error state, shown while a tab's data is still absent.
function TabPlaceholder({ loading, error }: { loading: boolean; error: string | null }) {
  if (error) return <div className="stats-state stats-error">{error}</div>;
  if (loading) return <div className="stats-state">Computing stats…</div>;
  return null;
}

export function StatsView() {
  const [tab, setTab] = useState<StatsTab>('overview');
  const [stats, setStats] = useState<BookStats | null>(null);
  const [operational, setOperational] = useState<OperationalActivitySummary | null>(null);
  const [localAi, setLocalAi] = useState<LocalAiStatus | null>(null);
  const [policy, setPolicy] = useState<LocalAiDevicePolicy | null>(null);

  // Each tab loads its own data independently so the fast Overview isn't blocked behind the heavy
  // git status (Activity) or embedding coverage (Local AI). Errors are per-source too, so one
  // failing tab doesn't blank the page.
  const [statsLoading, setStatsLoading] = useState(true);
  const [statsError, setStatsError] = useState<string | null>(null);
  const [localAiLoading, setLocalAiLoading] = useState(false);
  const [localAiError, setLocalAiError] = useState<string | null>(null);
  const [operationalLoading, setOperationalLoading] = useState(false);
  const [operationalError, setOperationalError] = useState<string | null>(null);

  const loadStats = useCallback(async () => {
    setStatsLoading(true);
    setStatsError(null);
    try {
      setStats(await api.bookStats());
    } catch (e) {
      setStatsError(String(e));
    } finally {
      setStatsLoading(false);
    }
  }, []);

  const loadLocalAi = useCallback(async () => {
    setLocalAiLoading(true);
    setLocalAiError(null);
    try {
      const [localAiStatus, devicePolicy] = await Promise.all([
        api.localAiStatus(),
        api.getLocalAiDevicePolicy(),
      ]);
      setLocalAi(localAiStatus);
      setPolicy(devicePolicy);
    } catch (e) {
      setLocalAiError(String(e));
    } finally {
      setLocalAiLoading(false);
    }
  }, []);

  const loadOperational = useCallback(async () => {
    setOperationalLoading(true);
    setOperationalError(null);
    try {
      setOperational(await api.operationalActivitySummary());
    } catch (e) {
      setOperationalError(String(e));
    } finally {
      setOperationalLoading(false);
    }
  }, []);

  // Overview (the default tab) needs only book stats, so fetch that eagerly on mount.
  useEffect(() => { loadStats(); }, [loadStats]);

  // Lazily fetch a heavier tab's data the first time it's opened. The error guards stop an auto
  // refetch loop after a failure — the Refresh button is the retry path.
  useEffect(() => {
    if (tab === 'local-ai' && localAi === null && !localAiLoading && localAiError === null) {
      loadLocalAi();
    } else if (tab === 'activity' && operational === null && !operationalLoading && operationalError === null) {
      loadOperational();
    }
  }, [
    tab, localAi, operational, localAiLoading, operationalLoading,
    localAiError, operationalError, loadLocalAi, loadOperational,
  ]);

  // Refresh only what the current tab shows (plus book stats, which back Overview/Distribution).
  const refresh = useCallback(() => {
    loadStats();
    if (tab === 'local-ai') loadLocalAi();
    else if (tab === 'activity') loadOperational();
  }, [tab, loadStats, loadLocalAi, loadOperational]);

  const modelDownloading = localAi?.model_provisioning.state === 'downloading';
  useEffect(() => {
    if (tab !== 'local-ai' || !modelDownloading) return undefined;
    const timer = window.setTimeout(() => {
      api.localAiStatus().then(setLocalAi).catch((e) => setLocalAiError(String(e)));
    }, LOCAL_AI_DOWNLOAD_POLL_MS);
    return () => window.clearTimeout(timer);
  }, [tab, modelDownloading, localAi]);

  // Which toggle's save failure `localAiError` currently shows, if any.
  const policyErrorKeyRef = useRef<'generate_note_embeddings' | 'pause_note_embeddings_on_battery' | null>(null);
  const togglePolicy = useCallback(async (
    key: 'generate_note_embeddings' | 'pause_note_embeddings_on_battery',
    value: boolean,
  ) => {
    if (!policy) return;
    const updated = { ...policy, [key]: value };
    setPolicy(updated);
    try {
      await api.updateLocalAiDevicePolicy(updated);
      // Clear only this toggle's own earlier error: another toggle's failure still stands.
      if (policyErrorKeyRef.current === key) {
        policyErrorKeyRef.current = null;
        setLocalAiError(null);
      }
    } catch (e) {
      // Re-read what is actually saved rather than reverting locally: a concurrent toggle's save
      // carried this toggle's optimistic value too, so the backend is the only reliable source.
      policyErrorKeyRef.current = key;
      setLocalAiError(String(e));
      try {
        setPolicy(await api.getLocalAiDevicePolicy());
      } catch (reloadError) {
        setLocalAiError(`${String(e)} (re-reading the saved policy also failed: ${String(reloadError)})`);
      }
    }
  }, [policy]);

  const typeEntries = useMemo(
    () => Object.entries(stats?.notes_by_type ?? {}).sort((a, b) => b[1] - a[1]),
    [stats],
  );
  const categoryEntries = useMemo(
    () => Object.entries(stats?.notes_by_category ?? {}).sort((a, b) => b[1] - a[1]),
    [stats],
  );

  const sortedPercent = stats && stats.total_notes > 0
    ? Math.round((stats.sorted_notes / stats.total_notes) * 100)
    : 0;


  return (
    <div className="stats-root">
      <PageHeader
        title="Book Statistics"
        secondary={
          <div className="stats-tabs">
            {(Object.keys(TAB_LABELS) as StatsTab[]).map((t) => (
              <button
                key={t}
                className={`stats-tab${tab === t ? ' active' : ''}`}
                onClick={() => setTab(t)}
              >
                {TAB_LABELS[t]}
              </button>
            ))}
          </div>
        }
      >
        <button className="stats-refresh-btn" onClick={refresh}>Refresh</button>
      </PageHeader>

      <div className="stats-body">
      {tab === 'overview' && (stats ? (
        <section className="stats-section">
          <h3 className="stats-section-title">Overview</h3>
          <div className="stats-grid">
            <StatCard label="Total notes" value={stats.total_notes} />
            <StatCard label="Sorted" value={stats.sorted_notes} sub={`${sortedPercent}% of total`} />
            <StatCard label="Unsorted" value={stats.unsorted_notes} sub="in inbox" />
            <StatCard label="Categories" value={stats.total_categories} />
            <StatCard label="Starred" value={stats.starred_notes} />
            <StatCard label="Hidden" value={stats.hidden_notes} />
            <StatCard label="Archived" value={stats.archived_notes} />
            <StatCard label="With location" value={stats.notes_with_location} />
            <StatCard label="Avg word count" value={stats.avg_word_count} sub="per note" />
            <StatCard label="With attachments" value={stats.notes_with_attachments} />
            <StatCard label="AI-generated" value={stats.ai_generated_notes} />
            <StatCard label="Uncategorized" value={stats.uncategorized_notes} sub="no tags" />
            <StatCard label="Created this week" value={stats.created_this_week} sub="last 7 days" />
            <StatCard label="Updated this week" value={stats.updated_this_week} sub="last 7 days" />
            <StatCard label="Overdue tasks" value={stats.overdue_tasks} sub="past due, not done" />
            <StatCard label="Core priority" value={stats.core_priority_notes} />
            <StatCard label="Scheduled for deletion" value={stats.scheduled_for_deletion} sub="in trash, pending purge" />
          </div>
        </section>
      ) : <TabPlaceholder loading={statsLoading} error={statsError} />)}

      {tab === 'local-ai' && (localAi ? (
        <>
          {/* A failed policy save lands here: the section below renders only its own action errors. */}
          {localAiError && <div className="stats-error" role="alert">{localAiError}</div>}
          <LocalAiSection
            localAi={localAi}
            policy={policy}
            onTogglePolicy={togglePolicy}
            onAction={async () => {
              if (!localAi.embedding_model_cached) {
                await api.downloadBuiltinModel(localAi.embedding_model_id);
              }
              // A phone's download only starts here; the backend queues the notes once it lands.
              if (localAi.embedding_model_cached || !deviceManagesModelDownload(localAi)) {
                await api.enqueueAllStaleEmbeddings();
              }
              await loadLocalAi();
            }}
            onRemoveModel={async () => {
              await api.removeLocalEmbeddingModel();
              await loadLocalAi();
            }}
          />
        </>
      ) : <TabPlaceholder loading={localAiLoading} error={localAiError} />)}

      {tab === 'activity' && (operational ? (
        <>
          <section className="stats-section">
            <h3 className="stats-section-title">Operational activity</h3>
            <div className="stats-grid">
              <StatCard
                label="External updates"
                value={operational.activity.external_updates_24h}
                sub={`${operational.activity.external_updates_7d} unique files in 7 days`}
              />
              <StatCard
                label="Updated notes"
                value={operational.activity.external_note_updates_24h}
                sub="external updates in 24 hours"
              />
              <StatCard
                label="Remote Loro merges"
                value={operational.activity.remote_loro_merges_7d}
                sub="last 7 days"
              />
              <StatCard
                label="Conflict copies"
                value={operational.activity.conflict_copies_7d}
                sub="last 7 days"
              />
            </div>
            <div className="stats-summary-panel">
              <SummaryRow
                label="Latest external update"
                value={formatRelativeTime(operational.activity.latest_external_update_at)}
              />
              <SummaryRow
                label="Latest remote Loro merge"
                value={formatRelativeTime(operational.activity.latest_remote_loro_merge_at)}
              />
              <SummaryRow
                label="Latest conflict path"
                value={operational.activity.latest_conflict_path ?? 'None'}
              />
            </div>
          </section>

          <section className="stats-section">
            <h3 className="stats-section-title">Repository and sync health</h3>
            <div className="stats-grid">
              <StatCard
                label="Git changes"
                value={operational.git.changed_file_count}
                sub={
                  operational.git.is_repository
                    ? `${operational.git.commit_safe_note_change_count} note files commit-ready`
                    : 'not a git repository'
                }
              />
              <StatCard
                label="Git branch"
                value={operational.git.branch ?? '—'}
                sub={operational.git.available ? 'repository status' : 'git unavailable'}
              />
              <StatCard
                label="Cloud providers"
                value={`${operational.cloud.connected_provider_count}`}
                sub={
                  operational.cloud.connected_provider_names.length > 0
                    ? operational.cloud.connected_provider_names.join(', ')
                    : 'none connected'
                }
              />
              <StatCard
                label="CRDT sidecars"
                value={`${operational.crdt.loro_sidecar_coverage_percent}%`}
                sub={`${operational.crdt.sidecar_count}/${operational.crdt.note_count} notes, ${operational.crdt.backend}`}
              />
            </div>
            {(operational.git.error || operational.cloud.error) && (
              <div className="stats-summary-panel">
                {operational.git.error && <SummaryRow label="Git note" value={operational.git.error} />}
                {operational.cloud.error && <SummaryRow label="Cloud note" value={operational.cloud.error} />}
              </div>
            )}
          </section>
        </>
      ) : <TabPlaceholder loading={operationalLoading} error={operationalError} />)}

      {tab === 'distribution' && (stats ? (
        <>
          {typeEntries.length > 0 && (
            <section className="stats-section">
              <h3 className="stats-section-title">Notes by type</h3>
              <div className="stats-bar-list">
                {typeEntries.map(([type, count]) => (
                  <div key={type} className="stats-bar-row">
                    <span className="stats-bar-label">{type}</span>
                    <div className="stats-bar-track">
                      <div
                        className="stats-bar-fill"
                        style={{ width: `${(count / stats.total_notes) * 100}%` }}
                      />
                    </div>
                    <span className="stats-bar-count">{count}</span>
                  </div>
                ))}
              </div>
            </section>
          )}

          {categoryEntries.length > 0 && (
            <section className="stats-section">
              <h3 className="stats-section-title">Notes per category</h3>
              <div className="stats-bar-list">
                {categoryEntries.slice(0, 20).map(([cat, count]) => {
                  const max = categoryEntries[0][1];
                  return (
                    <div key={cat} className="stats-bar-row">
                      <span className="stats-bar-label">#{cat}</span>
                      <div className="stats-bar-track">
                        <div
                          className="stats-bar-fill stats-bar-fill-secondary"
                          style={{ width: `${(count / max) * 100}%` }}
                        />
                      </div>
                      <span className="stats-bar-count">{count}</span>
                    </div>
                  );
                })}
                {categoryEntries.length > 20 && (
                  <p className="stats-hint">…and {categoryEntries.length - 20} more categories</p>
                )}
              </div>
            </section>
          )}
        </>
      ) : <TabPlaceholder loading={statsLoading} error={statsError} />)}
      </div>
    </div>
  );
}

function formatRelativeTime(value: string | null | undefined) {
  if (!value) return 'None';
  const timestamp = new Date(value).getTime();
  if (Number.isNaN(timestamp)) return value;
  const seconds = Math.max(0, Math.round((Date.now() - timestamp) / 1000));
  if (seconds < 60) return 'just now';
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `${minutes}m ago`;
  const hours = Math.round(minutes / 60);
  if (hours < 48) return `${hours}h ago`;
  return `${Math.round(hours / 24)}d ago`;
}
