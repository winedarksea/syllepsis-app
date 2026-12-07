// Unified settings page (gear icon). Gathers app-level prefs (theme, cloud LLM keys, about) and
// book-level config (privacy, sync, default model, advanced tuning) into one elegant panel.
//
// Three persistence tiers: theme → localStorage (via the store); cloud API keys → OS keychain
// (read only for explicit credential actions); book config → _config.yaml via section updaters.
// App-level sections always render; book-level sections only when a book is open.

import { useCallback, useEffect, useMemo, useState } from 'react';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { openUrl } from '@tauri-apps/plugin-opener';
import { listen } from '@tauri-apps/api/event';
import { api } from '../lib/api';
import type { Update } from '@tauri-apps/plugin-updater';
import { installUpdate } from '../lib/updater';
import { checkForUpdateReportingFailure } from './settings/updateCheck';
import { announceDeletedBookThenClose } from './settings/deletedBookOutcome';
import { SettingsNumberInput } from './settings/SettingsNumberInput';
import { useNumberFieldErrors } from './settings/numberFields';
import { SETTING_NUMBER_RANGES } from './settings/settingsNumberRanges';
import { useBookConfig } from './settings/useBookConfig';
import type { SaveConfigSection } from './settings/useBookConfig';
import { ForgetSyncStateButton } from './settings/ForgetSyncStateButton';
import { PendingMassDeletionRefusalBanner } from './settings/PendingMassDeletionRefusalBanner';
import { usePendingMassDeletionRefusals } from './settings/usePendingMassDeletionRefusals';
import {
  cloudSyncFinishedIsForOpenBook, describeSyncPassFailure, routeSyncPassRejection, useMassDeletionRefusalStore,
} from '../lib/massDeletionRefusalStore';
import { Field, Toggle } from './settings/SettingsFields';
import { EmbeddingImageFields } from './settings/EmbeddingImageFields';
import { ModelUnavailableNotice } from './settings/ModelUnavailableNotice';
import { useStore } from '../lib/store';
import type { ThemePref } from '../lib/store';
import type {
  BuildInfo, BookConfig, CloudLlmProviderDescriptor,
  PrivacyConfig, PublishConfig, PageMode, SyncConfig, SearchConfig, CleanupConfig, LlmConfig, ModelRef,
  EmbeddingConfig, LocalAiDevicePolicy, LocalModelAvailability, ModelManifest,
  CloudSyncProviderDescriptor, CloudSyncProviderStatus, PluginDescriptor,
  SyncReport, CloudSyncFinished, DeleteCurrentBookReport,
  SearchApiStatus,
} from '../types';
import {
  allThemes, themeById, themeSwatches, themeToJson, normalizeImportedTheme, BUILTIN_THEMES,
  resolveThemeStyle, type Theme,
} from '../theme/themes';
import { getIconSet } from '../theme/icons/sets';
import { Icon } from '../components/Icon';
import { useThemeStyle } from '../components/useThemeIcons';
import { PageHeader } from '../components/PageHeader';
import { CloudLlmModelPicker } from '../components/CloudLlmModelPicker';
import { usePinLockStore } from '../lib/pinLock';
import './SettingsView.css';

// Evocative section sub-text, varying by the active theme's flavor language.
const SUBTITLES = {
  settings:   { icelandic: 'Stillingar',      latin: 'Ordinatio' },
  appearance: { icelandic: 'Útlit',           latin: 'Aspectus' },
  ai:         { icelandic: 'Vélmenni',        latin: 'Machina' },
  privacy:    { icelandic: 'Vernd',           latin: 'Seclusio' },
  publishing: { icelandic: 'Útgáfa',          latin: 'Editio' },
  sync:       { icelandic: 'Samstilling',     latin: 'Concordia' },
  advanced:   { icelandic: 'Djúpstillingar',  latin: 'Profunda' },
  book:       { icelandic: 'Bókarstillingar', latin: 'Codex' },
  plugins:    { icelandic: 'Viðbætur',        latin: 'Additamenta' },
  api:        { icelandic: 'Leitarviðmót',   latin: 'Retrimentum' },
  about:      { icelandic: 'Um Syllepsis',    latin: 'De Syllepsi' },
  delete:     { icelandic: 'Eyða bók',        latin: 'Delere' },
} as const;

const THEME_OPTIONS: { value: ThemePref; icon: string; label: string }[] = [
  { value: 'light', icon: 'light_mode', label: 'Light' },
  { value: 'dark', icon: 'dark_mode', label: 'Dark' },
  { value: 'system', icon: 'contrast', label: 'System' },
];

const LOCAL_PROVIDER = 'local';
const LORO_URL = 'https://github.com/loro-dev/loro';

interface Props {
  // When opened as a modal on the launch screen, WizardShell supplies the title, so skip the
  // page header here.
  launchMode?: boolean;
}

export function SettingsView({ launchMode = false }: Props) {
  const { book, themePref, setThemePref, closeBook, hideUnsortedBadge, setHideUnsortedBadge } = useStore();
  const { flavorLang } = useThemeStyle();
  const [build, setBuild] = useState<BuildInfo | null>(null);
  const [descriptors, setDescriptors] = useState<CloudLlmProviderDescriptor[]>([]);
  const [plugins, setPlugins] = useState<PluginDescriptor[]>([]);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [advancedOpen, setAdvancedOpen] = useState(false);
  const [localAiPolicy, setLocalAiPolicy] = useState<LocalAiDevicePolicy | null>(null);
  const [embeddingModels, setEmbeddingModels] = useState<ModelManifest[]>([]);
  const [localModelAvailability, setLocalModelAvailability] = useState<LocalModelAvailability | null>(null);
  const [searchApiStatus, setSearchApiStatus] = useState<SearchApiStatus | null>(null);

  const reportError = useCallback((message: string) => {
    setNotice(null);
    setError(message);
  }, []);

  const loadCloud = useCallback(async () => {
    setDescriptors(await api.cloudLlmProviderDescriptors());
  }, []);

  useEffect(() => {
    api.getBuildInfo().then(setBuild).catch((e) => reportError(String(e)));
    loadCloud().catch((e) => reportError(String(e)));
    api.listPlugins().then(setPlugins).catch((e) => reportError(String(e)));
    api.getLocalAiDevicePolicy().then(setLocalAiPolicy).catch((e) => reportError(String(e)));
    api.builtinModelManifests()
      .then((manifests) => setEmbeddingModels(manifests.filter((manifest) => manifest.kind === 'embedding')))
      .catch((e) => reportError(String(e)));
    api.localModelAvailability().then(setLocalModelAvailability).catch((e) => reportError(String(e)));
    api.searchApiStatus().then(setSearchApiStatus).catch(() => undefined);
  }, [loadCloud, reportError]);

  const flash = useCallback((message: string) => {
    setNotice(message);
  }, []);

  const { config, saveConfigSection, reportConfigSaveError } = useBookConfig({
    bookOpen: book,
    onNotice: flash,
    onError: reportError,
  });

  return (
    <div className={`sv-root ${launchMode ? 'sv-modal' : ''}`}>
      {!launchMode && (
        <PageHeader
          title="Settings"
          secondary={<span className="sv-subtitle">{SUBTITLES.settings[flavorLang]}</span>}
        />
      )}

      {notice && <div className="sv-notice" onClick={() => setNotice(null)}>{notice}</div>}
      {error && <SettingsError message={error} onDismiss={() => setError(null)} />}
      {book && config?.config_file_error && (
        <p className="sv-error" role="alert">
          _config.yaml on disk cannot be read, so settings show its last readable version and saves are refused until it is fixed or removed: {config.config_file_error}
        </p>
      )}

      <div className="sv-scroll">
        {/* ── Appearance ── */}
        <Section title="Appearance" subtitle={SUBTITLES.appearance[flavorLang]}>
          <Field label="Mode" hint="Follows the system color scheme when set to System.">
            <div className="sv-segmented" role="radiogroup" aria-label="Theme mode">
              {THEME_OPTIONS.map((opt) => (
                <button
                  key={opt.value}
                  role="radio"
                  aria-checked={themePref === opt.value}
                  className={`sv-segment ${themePref === opt.value ? 'active' : ''}`}
                  onClick={() => setThemePref(opt.value)}
                >
                  <Icon name={opt.icon} size={16} />
                  <span>{opt.label}</span>
                </button>
              ))}
            </div>
          </Field>
          <ThemePicker onNotice={flash} onError={reportError} />
          <Field label="Show sidebar badges" hint="Displays count badges on the Notebox and Diagnostics sidebar items. Turn off to reduce visual noise.">
            <Toggle checked={!hideUnsortedBadge} onChange={(v) => setHideUnsortedBadge(!v)} />
          </Field>
        </Section>

        {/* ── AI & LLM ── */}
        <Section title="AI & Language Models" subtitle={SUBTITLES.ai[flavorLang]}>
          <CloudProvidersPanel
            descriptors={descriptors}
            onChanged={flash}
            onError={reportError}
          />
          {localAiPolicy && (
            <DeviceEmbeddingPanel
              value={localAiPolicy}
              onSaved={(policy) => {
                setLocalAiPolicy(policy);
                flash('Device embedding policy saved.');
              }}
              onError={reportError}
            />
          )}
          {book ? (
            config && (
              <LlmDefaultsPanel
                config={config}
                providers={descriptors}
                localModelAvailability={localModelAvailability}
                saveConfig={saveConfigSection}
                onSaved={() => { flash('AI defaults saved.'); }}
                onError={reportConfigSaveError}
              />
            )
          ) : (
            <p className="sv-locked">Open a book to set its default model and behavior.</p>
          )}
        </Section>

        {/* ── Book-level sections ── */}
        {book ? (
          config && (
            <>
              <Section title="Privacy & Security" subtitle={SUBTITLES.privacy[flavorLang]}>
                <PrivacyPanel
                  value={config.privacy}
                  saveConfig={saveConfigSection}
                  onSaved={() => { flash('Privacy saved.'); }}
                  onError={reportConfigSaveError}
                />
                <PinLockPanel onNotice={flash} onError={reportError} />
              </Section>

              <Section title="Publishing" subtitle={SUBTITLES.publishing[flavorLang]}>
                <PublishPanel
                  value={config.publish}
                  saveConfig={saveConfigSection}
                  onSaved={() => { flash('Publishing settings saved.'); }}
                  onNotice={flash}
                  onError={reportConfigSaveError}
                />
              </Section>

              <Section title="Sync & Backup" subtitle={SUBTITLES.sync[flavorLang]}>
                <SyncPanel
                  value={config.sync}
                  saveConfig={saveConfigSection}
                  onSaved={() => { flash('Sync saved.'); }}
                  onError={reportConfigSaveError}
                />
              </Section>

              <section className="sv-section">
                <button
                  className="sv-disclosure"
                  onClick={() => setAdvancedOpen((v) => !v)}
                  aria-expanded={advancedOpen}
                >
                  <Icon name={advancedOpen ? 'expand_more' : 'chevron_right'} size={18} />
                  <span className="sv-section-title">Advanced</span>
                  <span className="sv-section-subtitle">{SUBTITLES.advanced[flavorLang]}</span>
                </button>
                {advancedOpen && (
                  <div className="sv-section-body">
                    <p className="sv-hint">Tuning knobs for search ranking and cleanup timing. Change these only if you know what you're adjusting.</p>
                    <SearchPanel
                      value={config.search}
                      saveConfig={saveConfigSection}
                      onSaved={() => { flash('Search tuning saved.'); }}
                      onError={reportConfigSaveError}
                    />
                    <EmbeddingPanel
                      value={config.embedding}
                      saveConfig={saveConfigSection}
                      models={embeddingModels}
                      localModelAvailability={localModelAvailability}
                      onSaved={() => {
                        flash('Embedding configuration saved.');
                      }}
                      onError={reportConfigSaveError}
                    />
                    <CleanupPanel
                      value={config.cleanup}
                      saveConfig={saveConfigSection}
                      onSaved={() => { flash('Cleanup saved.'); }}
                      onError={reportConfigSaveError}
                    />
                  </div>
                )}
              </section>
            </>
          )
        ) : (
          <Section title="Book Settings" subtitle={SUBTITLES.book[flavorLang]}>
            <p className="sv-locked">Privacy, sync, and advanced tuning are stored per book. Open a book to configure them.</p>
            <DeviceCloudSyncPanel onError={reportError} />
          </Section>
        )}

        {/* ── Plugins ── */}
        <Section title="Plugins" subtitle={SUBTITLES.plugins[flavorLang]}>
          <PluginsPanel
            plugins={plugins}
            onPluginInstalled={(name) => {
              flash(`"${name}" installed — restart Syllepsis to load it.`);
            }}
            onPluginsChanged={() => {
              api.listPlugins().then(setPlugins).catch((e) => reportError(String(e)));
            }}
            onError={reportError}
          />
        </Section>

        {/* ── Local Search API ── */}
        <Section title="Local Search API" subtitle={SUBTITLES.api[flavorLang]}>
          {searchApiStatus ? (
            <SearchApiPanel
              status={searchApiStatus}
              onChanged={setSearchApiStatus}
              onError={reportError}
            />
          ) : (
            <p className="sv-hint">Loading…</p>
          )}
        </Section>

        {/* ── About ── */}
        <Section title="About" subtitle={SUBTITLES.about[flavorLang]}>
          <div className="sv-about">
            <div className="sv-about-mark">S</div>
            <div className="sv-about-text">
              <div className="sv-about-name">Syllepsis</div>
              <div className="sv-about-meta">
                Version {build?.version ?? '—'} · Built {build?.build_date ?? '—'}
              </div>
              <p className="sv-about-flavor">A local-first knowledge book</p>
            </div>
          </div>
          <UpdateChecker />
        </Section>

        {book && (
          <Section title="Delete Book" subtitle={SUBTITLES.delete[flavorLang]}>
            <DeleteBookPanel
              bookName={book.name}
              onDeleted={(report) => announceDeletedBookThenClose(report, closeBook)}
              onError={reportError}
            />
          </Section>
        )}
      </div>
    </div>
  );
}

// ── Layout primitives ──────────────────────────────────────────────────────────

function SettingsError({ message, onDismiss }: { message: string; onDismiss: () => void }) {
  const [copied, setCopied] = useState(false);
  const copyError = useCallback(async () => {
    const copiedToClipboard = await copyTextToClipboard(message);
    setCopied(copiedToClipboard);
  }, [message]);

  return (
    <div className="sv-error-panel" role="alert">
      <div className="sv-error-panel-head">
        <div className="sv-error-panel-title">
          <Icon name="error" size={18} />
          <span>Error</span>
        </div>
        <div className="sv-error-panel-actions">
          <button className="sv-btn sv-btn-compact" type="button" onClick={copyError}>
            {copied ? 'Copied' : 'Copy'}
          </button>
          <button className="sv-btn sv-btn-compact" type="button" onClick={onDismiss}>Dismiss</button>
        </div>
      </div>
      <pre className="sv-error-panel-message">{message}</pre>
    </div>
  );
}

/** Android WebViews do not always expose the asynchronous Clipboard API. */
async function copyTextToClipboard(text: string): Promise<boolean> {
  try {
    if (navigator.clipboard) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // Continue to the WebView-compatible fallback below.
  }
  const textarea = document.createElement('textarea');
  textarea.value = text;
  textarea.setAttribute('readonly', '');
  textarea.style.cssText = 'position:fixed;opacity:0;pointer-events:none';
  document.body.appendChild(textarea);
  textarea.select();
  const copied = document.execCommand('copy');
  textarea.remove();
  return copied;
}

// "Check for updates" control in the About section. Desktop-only under the hood: on mobile or
// in the dev browser the updater plugin is absent, and that failure is shown rather than
// reported as "up to date".
function UpdateChecker() {
  const [state, setState] = useState<
    | { kind: 'idle' }
    | { kind: 'checking' }
    | { kind: 'up-to-date' }
    | { kind: 'available'; version: string; notes?: string }
    | { kind: 'installing' }
    | { kind: 'error'; message: string }
  >({ kind: 'idle' });
  // Hold the pending Update object between "check" and "install" without re-rendering on it.
  const [pending, setPending] = useState<Update | null>(null);

  const onCheck = useCallback(async () => {
    setState({ kind: 'checking' });
    const result = await checkForUpdateReportingFailure();
    if (result.kind === 'available') {
      setPending(result.update);
      setState({ kind: 'available', version: result.update.version, notes: result.update.body });
      return;
    }
    setPending(null);
    setState(result.kind === 'failed' ? { kind: 'error', message: result.message } : { kind: 'up-to-date' });
  }, []);

  const onInstall = useCallback(async () => {
    if (!pending) return;
    setState({ kind: 'installing' });
    try {
      await installUpdate(pending);
    } catch (err) {
      setState({ kind: 'error', message: err instanceof Error ? err.message : String(err) });
    }
  }, [pending]);

  return (
    <div className="sv-update">
      {state.kind === 'available' ? (
        <div className="sv-update-row">
          <span>Version {state.version} is available.</span>
          <button className="sv-btn" onClick={onInstall}>Download &amp; restart</button>
        </div>
      ) : (
        <div className="sv-update-row">
          <button
            className="sv-btn"
            onClick={onCheck}
            disabled={state.kind === 'checking' || state.kind === 'installing'}
          >
            {state.kind === 'checking'
              ? 'Checking…'
              : state.kind === 'installing'
                ? 'Installing…'
                : 'Check for updates'}
          </button>
          {state.kind === 'up-to-date' && <span className="sv-update-note">You're up to date.</span>}
          {state.kind === 'error' && <span className="sv-update-error">{state.message}</span>}
        </div>
      )}
    </div>
  );
}

function Section({ title, subtitle, children }: { title: string; subtitle: string; children: React.ReactNode }) {
  return (
    <section className="sv-section">
      <div className="sv-section-head">
        <h3 className="sv-section-title">{title}</h3>
        <span className="sv-section-subtitle">{subtitle}</span>
      </div>
      <div className="sv-section-body">{children}</div>
    </section>
  );
}

function SaveBar({ saving, dirty, disabled = false, onSave }: { saving: boolean; dirty: boolean; disabled?: boolean; onSave: () => void }) {
  return (
    <div className="sv-savebar">
      <button className="sv-btn sv-btn-primary" disabled={saving || disabled || !dirty} onClick={onSave}>
        {saving ? 'Saving…' : 'Save'}
      </button>
    </div>
  );
}

// Small hook: a section's draft + dirty + save lifecycle around an updater command.
// `onError` receives the raw rejection so a stale-config refusal (`StaleConfigError`) stays typed.
function useSectionDraft<T>(value: T, save: (draft: T) => Promise<void>, onError: (error: unknown) => void) {
  const [draft, setDraft] = useState<T>(value);
  const [saving, setSaving] = useState(false);
  useEffect(() => { setDraft(value); }, [value]);
  const dirty = useMemo(() => JSON.stringify(draft) !== JSON.stringify(value), [draft, value]);
  const commit = useCallback(async () => {
    setSaving(true);
    try { await save(draft); }
    catch (e) { onError(e); }
    finally { setSaving(false); }
  }, [draft, save, onError]);
  return { draft, setDraft, dirty, saving, commit };
}

// ── Theme family picker (app-level) ────────────────────────────────────────────

// Renders 2–3 signature glyphs from a theme card's own icon set (not the active theme).
// Uses a simplified inline SVG — no store access, no hook — so card previews are independent.
function CardIcons({ t, customThemes }: { t: Theme; customThemes: Theme[] }) {
  const style = resolveThemeStyle(t.id, customThemes);
  const set = getIconSet(style.iconSet);
  const slots = (['graph', 'worlds', 'book'] as const).filter((s) => set[s]);
  if (slots.length === 0) return null;
  return (
    <div className="sv-card-icons">
      {slots.map((s) => {
        const icon = set[s]!;
        const paths = Array.isArray(icon.path) ? icon.path : [icon.path];
        return (
          <svg
            key={s}
            viewBox={icon.viewBox ?? '0 0 24 24'}
            width={16}
            height={16}
            fill="none"
            stroke="currentColor"
            strokeWidth="1.5"
            strokeLinecap="round"
            strokeLinejoin="round"
            aria-hidden
          >
            {paths.map((d, i) => <path key={i} d={d} />)}
          </svg>
        );
      })}
    </div>
  );
}

function ThemePicker({ onNotice, onError }: { onNotice: (m: string) => void; onError: (m: string) => void }) {
  const { theme, themeId, customThemes, setThemeId, addCustomTheme, removeCustomTheme } = useStore();
  const themes = allThemes(customThemes);

  const importTheme = useCallback(async () => {
    const selected = await openDialog({
      multiple: false,
      title: 'Import theme file',
      filters: [{ name: 'Theme', extensions: ['json'] }],
    });
    if (!selected || typeof selected !== 'string') return;
    try {
      const text = await api.readTextImportFile(selected);
      const { theme: imported, error } = normalizeImportedTheme(text);
      if (error || !imported) { onError(error ?? 'Could not read theme.'); return; }
      addCustomTheme(imported);
      onNotice(`Imported theme "${imported.name}".`);
    } catch (e) {
      onError(String(e));
    }
  }, [addCustomTheme, onNotice, onError]);

  const copyTemplate = useCallback(async () => {
    const active = themeById(themeId, customThemes) ?? BUILTIN_THEMES[0];
    try {
      await navigator.clipboard.writeText(themeToJson(active));
      onNotice('Current theme copied as a JSON template — edit it and import.');
    } catch (e) {
      onError(String(e));
    }
  }, [themeId, customThemes, onNotice, onError]);

  return (
    <div className="sv-themes">
      <div className="sv-themes-head">
        <div className="sv-field-label">
          <span>Theme</span>
          <span className="sv-field-hint">Each theme brings its own palette, visual style (graph edges, node shapes, dividers, grid), and signature icons. Import a JSON theme file, or copy the current theme as a starting template.</span>
        </div>
        <div className="sv-themes-actions">
          <button className="sv-btn" onClick={copyTemplate}>Copy template</button>
          <button className="sv-btn sv-btn-primary" onClick={importTheme}>Import theme…</button>
        </div>
      </div>
      <div className="sv-theme-grid">
        {themes.map((t) => (
          <button
            key={t.id}
            className={`sv-theme-card ${t.id === themeId ? 'active' : ''}`}
            onClick={() => setThemeId(t.id)}
            aria-pressed={t.id === themeId}
          >
            <div className="sv-swatches">
              {themeSwatches(t, theme).map((color, i) => (
                <span key={i} className="sv-swatch" style={{ background: color }} />
              ))}
            </div>
            <div className="sv-theme-meta">
              <span className="sv-theme-name">{t.name}</span>
              {t.builtin ? (
                <span className="sv-theme-tag">Built-in</span>
              ) : t.author ? (
                <span className="sv-theme-tag">by {t.author}</span>
              ) : null}
              <CardIcons t={t} customThemes={customThemes} />
            </div>
            {!t.builtin && (
              <span
                className="sv-theme-delete"
                role="button"
                tabIndex={0}
                title="Delete theme"
                aria-label={`Delete ${t.name}`}
                onClick={(e) => { e.stopPropagation(); removeCustomTheme(t.id); onNotice(`Removed "${t.name}".`); }}
                onKeyDown={(e) => { if (e.key === 'Enter') { e.stopPropagation(); removeCustomTheme(t.id); } }}
              >
                <Icon name="delete" size={15} />
              </span>
            )}
          </button>
        ))}
      </div>
    </div>
  );
}

// ── Cloud providers (device-level keychain) ────────────────────────────────────

function CloudProvidersPanel({ descriptors, onChanged, onError }: {
  descriptors: CloudLlmProviderDescriptor[];
  onChanged: (message: string) => void;
  onError: (message: string) => void;
}) {
  const [keys, setKeys] = useState<Record<string, string>>({});
  const [urls, setUrls] = useState<Record<string, string>>({});
  const [knownConfigured, setKnownConfigured] = useState<Record<string, boolean | undefined>>({});
  const [busy, setBusy] = useState<{ provider: string; operation: 'save' | 'clear' | 'test' } | null>(null);
  const [connectionFeedback, setConnectionFeedback] = useState<Record<string, {
    kind: 'success' | 'warning' | 'error';
    message: string;
  } | undefined>>({});

  const clearConnectionFeedback = useCallback((provider: string) => {
    setConnectionFeedback((current) => ({ ...current, [provider]: undefined }));
  }, []);

  const save = useCallback(async (descriptor: CloudLlmProviderDescriptor) => {
    const provider = descriptor.provider;
    const apiKey = keys[provider]?.trim();
    const baseUrl = urls[provider]?.trim();
    if (!apiKey && !baseUrl) return;
    setBusy({ provider, operation: 'save' });
    try {
      // null leaves the stored value unchanged; only send fields the user actually typed.
      await api.saveCloudLlmProviderSettings({
        provider,
        api_key: apiKey ? apiKey : null,
        base_url: baseUrl ? baseUrl : null,
      });
      setKeys((k) => ({ ...k, [provider]: '' }));
      setUrls((u) => ({ ...u, [provider]: '' }));
      setKnownConfigured((current) => ({ ...current, [provider]: true }));
      clearConnectionFeedback(provider);
      onChanged(`${descriptor.display_name} credentials saved.`);
    } catch (e) {
      onError(String(e));
    } finally {
      setBusy(null);
    }
  }, [clearConnectionFeedback, keys, urls, onChanged, onError]);

  const clear = useCallback(async (descriptor: CloudLlmProviderDescriptor) => {
    setBusy({ provider: descriptor.provider, operation: 'clear' });
    try {
      await api.clearCloudLlmProviderSettings(descriptor.provider);
      setKnownConfigured((current) => ({ ...current, [descriptor.provider]: false }));
      clearConnectionFeedback(descriptor.provider);
      onChanged(`${descriptor.display_name} credentials cleared.`);
    } catch (e) {
      onError(String(e));
    } finally {
      setBusy(null);
    }
  }, [clearConnectionFeedback, onChanged, onError]);

  const testConnection = useCallback(async (descriptor: CloudLlmProviderDescriptor) => {
    const provider = descriptor.provider;
    setBusy({ provider, operation: 'test' });
    clearConnectionFeedback(provider);
    try {
      const result = await api.testCloudLlmProviderConnection({
        provider,
        api_key: keys[provider]?.trim() || null,
        base_url: urls[provider]?.trim() || null,
      });
      const authenticationFeedback = {
        verified: {
          kind: 'success' as const,
          message: `Authenticated · ${result.model_count} model${result.model_count === 1 ? '' : 's'} reported`,
        },
        not_required: {
          kind: 'warning' as const,
          message: `Connected · ${result.model_count} models reported, but the endpoint also works without the API key`,
        },
        not_tested: {
          kind: 'success' as const,
          message: `Connected without authentication · ${result.model_count} model${result.model_count === 1 ? '' : 's'} reported`,
        },
        inconclusive: {
          kind: 'warning' as const,
          message: `Connected · ${result.model_count} models reported; authentication enforcement could not be confirmed`,
        },
      }[result.authentication_status];
      setKnownConfigured((current) => ({ ...current, [provider]: true }));
      setConnectionFeedback((current) => ({
        ...current,
        [provider]: authenticationFeedback,
      }));
    } catch (e) {
      setConnectionFeedback((current) => ({
        ...current,
        [provider]: { kind: 'error', message: String(e) },
      }));
    } finally {
      setBusy(null);
    }
  }, [clearConnectionFeedback, keys, urls]);

  return (
    <div className="sv-providers">
      <p className="sv-hint">API keys are stored in your operating system keychain, never written to the book or synced. Test connection checks the entered or saved credentials by listing models; it does not generate text or consume model tokens.</p>
      {descriptors.map((d) => {
        const configured = knownConfigured[d.provider];
        const feedback = connectionFeedback[d.provider];
        return (
          <div key={d.provider} className="sv-provider">
            <div className="sv-provider-head">
              <span className="sv-provider-name">{d.display_name}</span>
              <span className={`sv-badge ${configured === true ? 'ok' : 'off'}`}>
                {configured === true ? 'Configured' : configured === false ? 'Cleared' : 'Keychain-backed'}
              </span>
            </div>
            <div className="sv-provider-fields">
              <input
                type="password"
                className="sv-input"
                placeholder="API key (leave blank to use a saved key)"
                value={keys[d.provider] ?? ''}
                onChange={(e) => {
                  setKeys((k) => ({ ...k, [d.provider]: e.target.value }));
                  clearConnectionFeedback(d.provider);
                }}
              />
              {d.base_url_required && (
                <input
                  type="text"
                  className="sv-input"
                  placeholder="Base URL (leave blank to use a saved URL)"
                  value={urls[d.provider] ?? ''}
                  onChange={(e) => {
                    setUrls((u) => ({ ...u, [d.provider]: e.target.value }));
                    clearConnectionFeedback(d.provider);
                  }}
                />
              )}
            </div>
            <div className="sv-provider-footer">
              <div
                className={`sv-connection-feedback ${feedback?.kind ?? ''}`}
                role="status"
                aria-live="polite"
              >
                {feedback && (
                  <>
                    <Icon
                      name={feedback.kind === 'success' ? 'check_circle' : feedback.kind === 'warning' ? 'info' : 'error'}
                      size={15}
                    />
                    <span>{feedback.message}</span>
                  </>
                )}
              </div>
              <div className="sv-savebar">
                <button
                  className="sv-btn sv-btn-test"
                  disabled={busy !== null}
                  onClick={() => testConnection(d)}
                >
                  <Icon name="network_check" size={16} />
                  {busy?.provider === d.provider && busy.operation === 'test' ? 'Testing…' : 'Test connection'}
                </button>
                <button
                  className="sv-btn sv-btn-primary"
                  disabled={busy !== null || (!keys[d.provider]?.trim() && !urls[d.provider]?.trim())}
                  onClick={() => save(d)}
                >
                  {busy?.provider === d.provider && busy.operation === 'save' ? 'Saving…' : 'Save'}
                </button>
                <button className="sv-btn" disabled={busy !== null} onClick={() => clear(d)}>
                  {busy?.provider === d.provider && busy.operation === 'clear' ? 'Clearing…' : 'Clear saved'}
                </button>
              </div>
            </div>
          </div>
        );
      })}
    </div>
  );
}

// ── Default model & behavior (book-level llm config) ────────────────────────────

export function LlmDefaultsPanel({ config, providers, localModelAvailability = null, saveConfig, onSaved, onError }: {
  config: BookConfig;
  providers: CloudLlmProviderDescriptor[];
  /** Null while loading: no availability notice is shown. */
  localModelAvailability?: LocalModelAvailability | null;
  saveConfig: SaveConfigSection;
  onSaved: (updated: BookConfig) => void;
  /** Receives the raw rejection (a `StaleConfigError` or a message). */
  onError: (error: unknown) => void;
}) {
  const llm = config.llm;
  const [enabled, setEnabled] = useState(llm.enabled);
  const [autoAccept, setAutoAccept] = useState(llm.auto_accept);
  const [maxTokens, setMaxTokens] = useState(llm.max_new_tokens);
  const [provider, setProvider] = useState(llm.provider);
  // Representative model used by all routes; the bundled id stands in for "local".
  const [model, setModel] = useState(llm.provider === LOCAL_PROVIDER ? '' : llm.routing.summarize.model);
  const [saving, setSaving] = useState(false);
  const { hasInvalidNumberFields, reportFieldValidity } = useNumberFieldErrors();

  useEffect(() => {
    setEnabled(llm.enabled);
    setAutoAccept(llm.auto_accept);
    setMaxTokens(llm.max_new_tokens);
    setProvider(llm.provider);
    setModel(llm.provider === LOCAL_PROVIDER ? '' : llm.routing.summarize.model);
  }, [llm]);

  const save = useCallback(async () => {
    const isLocal = provider === LOCAL_PROVIDER;
    if (!isLocal && !model.trim()) return;
    const ref: ModelRef = { provider, model: isLocal ? llm.local_model : model.trim() };
    const next: LlmConfig = {
      ...llm,
      enabled,
      auto_accept: autoAccept,
      max_new_tokens: maxTokens,
      provider,
      // Spread first: slots this form does not edit (e.g. a hand-set `unify`) must survive a save.
      routing: {
        ...llm.routing,
        summarize: ref, fact_check: ref, devils_advocate: ref,
        grammar: ref, category_suggest: ref, rewrite: ref, import_split: ref,
      },
    };
    setSaving(true);
    try {
      onSaved(await saveConfig('llm', next, (expected) => api.updateLlmConfig(next, expected)));
    } catch (e) {
      onError(e);
    } finally {
      setSaving(false);
    }
  }, [provider, model, enabled, autoAccept, maxTokens, llm, saveConfig, onSaved, onError]);

  const isLocal = provider === LOCAL_PROVIDER;
  const dirty =
    enabled !== llm.enabled || autoAccept !== llm.auto_accept || maxTokens !== llm.max_new_tokens ||
    provider !== llm.provider || (!isLocal && model.trim() !== llm.routing.summarize.model);

  return (
    <div className="sv-subpanel">
      <Field label="AI features" hint="Master switch for all summarize, fact-check, rewrite, and other AI actions.">
        <Toggle checked={enabled} onChange={setEnabled} />
      </Field>
      <Field label="Default model" hint="The default for every AI action. Individual tools (fact-check, rewrite…) can override it when you run them.">
        <div className="sv-inline">
          <select className="sv-input" value={provider} onChange={(e) => setProvider(e.target.value)}>
            <option value={LOCAL_PROVIDER}>Local (bundled model)</option>
            {providers.map((p) => (
              <option key={p.provider} value={p.provider}>{p.display_name}</option>
            ))}
          </select>
          {!isLocal && (
            <CloudLlmModelPicker
              key={provider}
              provider={provider}
              value={model}
              onChange={setModel}
              selectClassName="sv-input"
              inputClassName="sv-input"
              modelPlaceholder="Model name (e.g. claude-sonnet-4-6)"
            />
          )}
        </div>
        {isLocal && <ModelUnavailableNotice availability={localModelAvailability} modelId={llm.local_model} />}
      </Field>
      <Field label="Auto-accept proposals" hint="Apply generated proposals immediately instead of queuing them for review.">
        <Toggle checked={autoAccept} onChange={setAutoAccept} />
      </Field>
      <Field label="Max new tokens" hint="Upper bound on local generation length (bounds latency on CPU).">
        <SettingsNumberInput field="max_new_tokens" range={SETTING_NUMBER_RANGES.llm.max_new_tokens} value={maxTokens} onChange={setMaxTokens} step={64} onFieldValidity={reportFieldValidity} />
      </Field>
      <SaveBar saving={saving} dirty={dirty} disabled={(!isLocal && !model.trim()) || hasInvalidNumberFields} onSave={save} />
    </div>
  );
}

// ── Privacy ─────────────────────────────────────────────────────────────────────

function PrivacyPanel({ value, saveConfig, onSaved, onError }: {
  value: PrivacyConfig; saveConfig: SaveConfigSection; onSaved: (updated: BookConfig) => void; onError: (error: unknown) => void;
}) {
  const { draft, setDraft, dirty, saving, commit } = useSectionDraft(
    value,
    async (d) => { onSaved(await saveConfig('privacy', d, (expected) => api.updatePrivacyConfig(d, expected))); },
    onError,
  );
  const { hasInvalidNumberFields, reportFieldValidity } = useNumberFieldErrors();
  return (
    <div className="sv-subpanel">
      <Field label="Unlock delay (hours)" hint="Wait before a proposed rewrite to a locked note may merge.">
        <SettingsNumberInput field="unlock_delay_hours" range={SETTING_NUMBER_RANGES.privacy.unlock_delay_hours} value={draft.unlock_delay_hours} onChange={(n) => setDraft({ ...draft, unlock_delay_hours: n })} onFieldValidity={reportFieldValidity} />
      </Field>
      <Field label="Confirmation delay (hours)" hint="Wait before a delete or unlock confirmation takes effect.">
        <SettingsNumberInput field="confirmation_delay_hours" range={SETTING_NUMBER_RANGES.privacy.confirmation_delay_hours} value={draft.confirmation_delay_hours} onChange={(n) => setDraft({ ...draft, confirmation_delay_hours: n })} onFieldValidity={reportFieldValidity} />
      </Field>
      <Field label="PIN-lock idle timeout (minutes)" hint="Auto-relock an unlocked PIN-lock session after this many minutes of inactivity. 0 = never.">
        <SettingsNumberInput field="pin_idle_relock_minutes" range={SETTING_NUMBER_RANGES.privacy.pin_idle_relock_minutes} value={draft.pin_idle_relock_minutes} onChange={(n) => setDraft({ ...draft, pin_idle_relock_minutes: n })} onFieldValidity={reportFieldValidity} />
      </Field>
      <SaveBar saving={saving} dirty={dirty} disabled={hasInvalidNumberFields} onSave={commit} />
    </div>
  );
}

// ── PIN-locked notes (privacy-security.md "PIN-Locked Notes") ──────────────────

function PinLockPanel({ onNotice, onError }: { onNotice: (m: string) => void; onError: (m: string) => void }) {
  const status = usePinLockStore((s) => s.status);
  const refresh = usePinLockStore((s) => s.refresh);
  useEffect(() => { refresh(); }, [refresh]);

  const [pin, setPin] = useState('');
  const [confirmPin, setConfirmPin] = useState('');
  const [hint, setHint] = useState('');
  const [oldPin, setOldPin] = useState('');
  const [mode, setMode] = useState<'set' | 'change' | 'remove'>('set');
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    setPin('');
    setConfirmPin('');
    setOldPin('');
  }, [mode]);

  const resetForm = () => { setPin(''); setConfirmPin(''); setOldPin(''); setHint(''); };

  const submitNewPin = useCallback(async () => {
    if (pin.length < 4) { onError('PIN must be at least 4 characters.'); return; }
    if (pin !== confirmPin) { onError('PINs do not match.'); return; }
    setBusy(true);
    try {
      await api.setBookPin(pin, hint || null);
      await refresh();
      resetForm();
      onNotice('Book PIN set. Forgetting it is unrecoverable — the hint above is your only aid.');
    } catch (e) {
      onError(String(e));
    } finally {
      setBusy(false);
    }
  }, [pin, confirmPin, hint, refresh, onNotice, onError]);

  const submitChangePin = useCallback(async () => {
    if (pin.length < 4) { onError('New PIN must be at least 4 characters.'); return; }
    if (pin !== confirmPin) { onError('New PINs do not match.'); return; }
    setBusy(true);
    try {
      const changed = await api.changeBookPin(oldPin, pin, hint || null);
      await refresh();
      resetForm();
      const recoveredCount = changed.notes_recovered_from_stale_base.length;
      onNotice(recoveredCount === 0
        ? 'Book PIN changed — every locked note was re-encrypted under the new PIN.'
        : `Book PIN changed. ${recoveredCount} locked note${recoveredCount === 1 ? '' : 's'} could not be read and `
          + 'were re-encrypted from an older plaintext copy: open and check them.');
    } catch (e) {
      onError(String(e));
    } finally {
      setBusy(false);
    }
  }, [oldPin, pin, confirmPin, hint, refresh, onNotice, onError]);

  const submitRemovePin = useCallback(async () => {
    setBusy(true);
    try {
      await api.removeBookPin(oldPin);
      await refresh();
      resetForm();
      setMode('set');
      onNotice('Book PIN removed — every locked note was decrypted back to plaintext.');
    } catch (e) {
      onError(String(e));
    } finally {
      setBusy(false);
    }
  }, [oldPin, refresh, onNotice, onError]);

  const lockNow = useCallback(async () => {
    setBusy(true);
    try {
      await api.lockBookNow();
      await refresh();
    } catch (e) {
      onError(String(e));
    } finally {
      setBusy(false);
    }
  }, [refresh, onError]);

  if (!status) return <p className="sv-hint">Loading PIN-lock status…</p>;

  return (
    <div className="sv-subpanel">
      <p className="sv-hint">
        One PIN protects every note you individually lock in this book (toggled per-note in the editor's Privacy section).
        There is no recovery for a forgotten PIN besides the hint you write here — write it down somewhere safe.
      </p>

      {status.configured ? (
        <>
          <p className="sv-hint">
            Session: <strong>{status.unlocked ? 'unlocked' : 'locked'}</strong>
            {status.hint ? ` — hint: “${status.hint}”` : ' — no hint set'}
          </p>
          <div className="sv-savebar">
            <button className="sv-btn" disabled={busy || !status.unlocked} onClick={lockNow}>Lock now</button>
          </div>

          <div className="sv-choice-row">
            <label className={`sv-choice-option${mode === 'change' ? ' active' : ''}`}>
              <input type="radio" name="pinlock-mode" checked={mode === 'change'} onChange={() => setMode('change')} />
              Change PIN
            </label>
            <label className={`sv-choice-option${mode === 'remove' ? ' active' : ''}`}>
              <input type="radio" name="pinlock-mode" checked={mode === 'remove'} onChange={() => setMode('remove')} />
              Remove PIN
            </label>
          </div>

          <Field label="Current PIN">
            <input type="password" className="sv-input" value={oldPin} onChange={(e) => setOldPin(e.target.value)} />
          </Field>

          {mode === 'change' && (
            <>
              <Field label="New PIN">
                <input type="password" className="sv-input" value={pin} onChange={(e) => setPin(e.target.value)} />
              </Field>
              <Field label="Confirm new PIN">
                <input type="password" className="sv-input" value={confirmPin} onChange={(e) => setConfirmPin(e.target.value)} />
              </Field>
              <Field label="Hint (optional)">
                <input className="sv-input" value={hint} onChange={(e) => setHint(e.target.value)} />
              </Field>
              <div className="sv-savebar">
                <button className="sv-btn sv-btn-primary" disabled={busy || !oldPin || !pin} onClick={submitChangePin}>
                  {busy ? 'Changing…' : 'Change PIN'}
                </button>
              </div>
            </>
          )}

          {mode === 'remove' && (
            <>
              <p className="sv-hint">Removing the PIN decrypts every currently-locked note back to plaintext.</p>
              <div className="sv-savebar">
                <button className="sv-btn sv-btn-primary" disabled={busy || !oldPin} onClick={submitRemovePin}>
                  {busy ? 'Removing…' : 'Remove PIN'}
                </button>
              </div>
            </>
          )}
        </>
      ) : (
        <>
          <Field label="New PIN">
            <input type="password" className="sv-input" value={pin} onChange={(e) => setPin(e.target.value)} />
          </Field>
          <Field label="Confirm PIN">
            <input type="password" className="sv-input" value={confirmPin} onChange={(e) => setConfirmPin(e.target.value)} />
          </Field>
          <Field label="Hint (optional)" hint="Shown on the unlock prompt and on new devices. Never store the PIN itself here.">
            <input className="sv-input" value={hint} onChange={(e) => setHint(e.target.value)} />
          </Field>
          <div className="sv-savebar">
            <button className="sv-btn sv-btn-primary" disabled={busy || !pin} onClick={submitNewPin}>
              {busy ? 'Setting…' : 'Set PIN'}
            </button>
          </div>
        </>
      )}
    </div>
  );
}

// ── Publishing ────────────────────────────────────────────────────────────────

function PublishPanel({ value, saveConfig, onSaved, onNotice, onError }: {
  value: PublishConfig;
  saveConfig: SaveConfigSection;
  onSaved: (updated: BookConfig) => void;
  onNotice: (m: string) => void;
  onError: (error: unknown) => void;
}) {
  const { draft, setDraft, dirty, saving, commit } = useSectionDraft(
    value,
    async (d) => { onSaved(await saveConfig('publish', d, (expected) => api.updatePublishConfig(d, expected))); },
    onError,
  );
  const set = (patch: Partial<PublishConfig>) => setDraft({ ...draft, ...patch });
  const [refreshing, setRefreshing] = useState(false);
  const refreshGitignore = useCallback(async () => {
    setRefreshing(true);
    try {
      const report = await api.refreshPrivateGitignore();
      const n = report.excluded_paths.length;
      onNotice(`${n} path${n !== 1 ? 's' : ''} excluded from git publish.`);
    } catch (e) {
      onError(String(e));
    } finally {
      setRefreshing(false);
    }
  }, [onNotice, onError]);

  return (
    <div className="sv-subpanel">
      <p className="sv-hint">Site metadata and page layout for the read-only static site. Publish it from the Book View header.</p>
      <Field label="Site title" hint="Defaults to the book name when left blank.">
        <input
          className="sv-input"
          value={draft.site_title ?? ''}
          placeholder="(book name)"
          onChange={(e) => set({ site_title: e.target.value || null })}
        />
      </Field>
      <Field label="Author">
        <input
          className="sv-input"
          value={draft.author ?? ''}
          onChange={(e) => set({ author: e.target.value || null })}
        />
      </Field>
      <Field label="Description" hint="Meta description for the index page.">
        <input
          className="sv-input"
          value={draft.description ?? ''}
          onChange={(e) => set({ description: e.target.value || null })}
        />
      </Field>
      <Field label="Base URL" hint="Absolute URL where the site will be hosted.">
        <input
          className="sv-input"
          value={draft.base_url ?? ''}
          placeholder="https://example.com/book"
          onChange={(e) => set({ base_url: e.target.value || null })}
        />
      </Field>
      <Field label="Page layout">
        <select
          className="sv-input"
          value={draft.page_mode}
          onChange={(e) => set({ page_mode: e.target.value as PageMode })}
        >
          <option value="single">Single page</option>
          <option value="per_chapter">Per chapter</option>
          <option value="per_note">Per note</option>
        </select>
      </Field>
      <SaveBar saving={saving} dirty={dirty} onSave={commit} />
      <div className="sv-subhead">Git exclusions</div>
      <Field label="Refresh git exclusions" hint="Rewrites .gitignore so publish-excluded and private notes stay out of a git-published repository.">
        <button className="sv-btn" disabled={refreshing} onClick={refreshGitignore}>
          {refreshing ? 'Refreshing…' : 'Refresh git exclusions'}
        </button>
      </Field>
    </div>
  );
}

// ── Sync ────────────────────────────────────────────────────────────────────────

function upsertCloudProviderStatus(
  statuses: CloudSyncProviderStatus[],
  nextStatus: CloudSyncProviderStatus,
): CloudSyncProviderStatus[] {
  const replacedStatuses = statuses.map((status) =>
    status.provider === nextStatus.provider ? nextStatus : status
  );
  return replacedStatuses.some((status) => status.provider === nextStatus.provider)
    ? replacedStatuses
    : [...statuses, nextStatus];
}

function markActiveCloudProvider(
  statuses: CloudSyncProviderStatus[],
  activeProvider: string,
): CloudSyncProviderStatus[] {
  return statuses.map((status) => ({
    ...status,
    active_for_current_book: status.provider === activeProvider,
  }));
}

function cloudSyncReportSummary(report: SyncReport): string {
  const parts = [
    `Cloud sync complete. ${report.pushed.length} pushed`,
    `${report.pulled.length} pulled`,
    `${report.merged.length} merged`,
    `${report.conflicted.length} conflicted`,
    `${report.deleted_local.length + report.deleted_remote.length} deleted`,
    `${report.skipped} unchanged`,
  ];
  if (report.deferred.length > 0) {
    parts.push(`${report.deferred.length} left for the next sync`);
  }
  if (report.persistently_deferred.length > 0) {
    parts.push(`${report.persistently_deferred.length} still not syncing after several tries`);
  }
  if (report.unreadable_index_fragments.length > 0) {
    parts.push(`${report.unreadable_index_fragments.length} unreadable sync index file(s)`);
  }
  return `${parts.join(', ')}.`;
}

function DeviceCloudSyncPanel({ onError }: { onError: (m: string) => void }) {
  const [cloudProviders, setCloudProviders] = useState<CloudSyncProviderDescriptor[]>([]);
  const [cloudStatuses, setCloudStatuses] = useState<CloudSyncProviderStatus[]>([]);
  const [busy, setBusy] = useState<string | null>(null);
  const [feedback, setFeedback] = useState<Record<string, string>>({});

  const loadCloud = useCallback(async () => {
    const [providers, statuses] = await Promise.all([
      api.cloudSyncProviderDescriptors(),
      api.cloudSyncProviderStatuses(),
    ]);
    setCloudProviders(providers);
    setCloudStatuses(statuses);
  }, []);

  useEffect(() => {
    loadCloud().catch((e) => onError(String(e)));
  }, [loadCloud, onError]);

  useEffect(() => {
    let unlistenCompleted: (() => void) | undefined;
    let unlistenFailed: (() => void) | undefined;
    let disposed = false;

    Promise.all([
      listen<CloudSyncProviderStatus>('cloud-sync://oauth-completed', (event) => {
        setCloudStatuses((prev) => upsertCloudProviderStatus(prev, event.payload));
        setFeedback((current) => ({
          ...current,
          [event.payload.provider]: 'Authorization complete.',
        }));
        setBusy(null);
      }),
      listen<string>('cloud-sync://oauth-failed', (event) => {
        setBusy(null);
        onError(event.payload);
      }),
    ]).then(([completed, failed]) => {
      if (disposed) {
        completed();
        failed();
        return;
      }
      unlistenCompleted = completed;
      unlistenFailed = failed;
    }).catch((error) => onError(String(error)));

    return () => {
      disposed = true;
      unlistenCompleted?.();
      unlistenFailed?.();
    };
  }, [onError]);

  const cloudStatus = (provider: string) => cloudStatuses.find((status) => status.provider === provider);

  const connectCloud = useCallback(async (provider: string) => {
    setBusy(provider);
    try {
      const start = await api.connectCloudSyncProvider(provider);
      await openUrl(start.auth_url);
    } catch (e) {
      setBusy(null);
      onError(String(e));
    }
  }, [onError]);

  const disconnectCloud = useCallback(async (provider: string) => {
    useMassDeletionRefusalStore.getState().discardPendingRefusal();
    setBusy(provider);
    try {
      const status = await api.disconnectCloudSyncProvider(provider);
      setCloudStatuses((current) => upsertCloudProviderStatus(current, status));
      setFeedback((current) => {
        const next = { ...current };
        delete next[provider];
        return next;
      });
    } catch (e) { onError(String(e)); }
    finally { setBusy(null); }
  }, [onError]);

  return (
    <div className="sv-subpanel">
      <div className="sv-subhead">Cloud Sync Accounts</div>
      <p className="sv-hint">Authorize cloud accounts here, then use Load from Cloud on the launch screen to open an existing notebook.</p>
      <div className="sv-providers">
        {cloudProviders.map((provider) => {
          const status = cloudStatus(provider.provider);
          return (
            <div key={provider.provider} className="sv-provider">
              <div className="sv-provider-head">
                <span className="sv-provider-name">{provider.display_name}</span>
                <span className={`sv-pill ${status?.connected ? 'ok' : ''}`}>
                  {status?.connected ? 'Connected' : status ? 'Disconnected' : 'Keychain-backed'}
                </span>
              </div>
              <div className="sv-actions">
                <button className="sv-btn" disabled={busy === provider.provider} onClick={() => connectCloud(provider.provider)}>
                  {status?.connected ? 'Reconnect' : 'Authorize / Reauthorize'}
                </button>
                <button className="sv-btn" disabled={busy === provider.provider} onClick={() => disconnectCloud(provider.provider)}>Disconnect saved</button>
              </div>
              {feedback[provider.provider] && (
                <p className="sv-connection-feedback success">{feedback[provider.provider]}</p>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}

function SyncPanel({ value, saveConfig, onSaved, onError }: {
  value: SyncConfig; saveConfig: SaveConfigSection; onSaved: (updated: BookConfig) => void; onError: (error: unknown) => void;
}) {
  const [cloudProviders, setCloudProviders] = useState<CloudSyncProviderDescriptor[]>([]);
  const [cloudStatuses, setCloudStatuses] = useState<CloudSyncProviderStatus[]>([]);
  const [cloudFeedback, setCloudFeedback] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState<string | null>(null);

  const { draft, setDraft, dirty, saving, commit } = useSectionDraft(
    value,
    async (d) => { onSaved(await saveConfig('sync', d, (expected) => api.updateSyncConfig(d, expected))); },
    onError,
  );
  const { hasInvalidNumberFields, reportFieldValidity } = useNumberFieldErrors();
  const pendingRefusals = usePendingMassDeletionRefusals(onError);

  const loadCloud = useCallback(async () => {
    const [providers, statuses] = await Promise.all([
      api.cloudSyncProviderDescriptors(),
      api.cloudSyncProviderStatuses(),
    ]);
    setCloudProviders(providers);
    setCloudStatuses(statuses);
  }, []);

  useEffect(() => {
    loadCloud().catch((e) => onError(String(e)));
  }, [loadCloud, onError]);

  const runCloudSync = useCallback(async (provider: string) => {
    // The sync runs off the IPC worker; results arrive via the `cloud-sync-finished` listener
    // below, so we only kick it off here and let busy clear when the event lands.
    setBusy(provider);
    setCloudFeedback((current) => ({ ...current, [provider]: 'Syncing to cloud...' }));
    const bookPathAtStart = useStore.getState().book?.path ?? null;
    try {
      await api.syncManagedCloudNow(provider);
    } catch (e) {
      setCloudFeedback((current) => {
        const next = { ...current };
        delete next[provider];
        return next;
      });
      setBusy(null);
      if (routeSyncPassRejection(e, { kind: 'cloud', provider }, bookPathAtStart)) return;
      onError(describeSyncPassFailure(e));
    }
  }, [onError]);

  useEffect(() => {
    let unlistenCompleted: (() => void) | undefined;
    let unlistenFailed: (() => void) | undefined;
    let unlistenSync: (() => void) | undefined;
    let disposed = false;

    Promise.all([
      listen<CloudSyncProviderStatus>('cloud-sync://oauth-completed', (event) => {
        setCloudStatuses((prev) => upsertCloudProviderStatus(prev, event.payload));
        setCloudFeedback((current) => ({
          ...current,
          [event.payload.provider]: 'Authorization complete. Choose Use for this notebook to enable sync.',
        }));
        setBusy(null);
      }),
      listen<string>('cloud-sync://oauth-failed', (event) => {
        setBusy(null);
        onError(event.payload);
      }),
      listen<CloudSyncFinished>('cloud-sync-finished', (event) => {
        // A pass that finished for a notebook that is no longer open says nothing about this one.
        if (!cloudSyncFinishedIsForOpenBook(event.payload)) return;
        const { provider, report, error, mass_deletion_refusal } = event.payload;
        // Only react to syncs the user kicked off from this panel (busy === provider); background
        // and note-finished syncs also emit this event but should not steal the UI.
        setBusy((current) => (current === provider ? null : current));
        if (mass_deletion_refusal) {
          // The mass-deletion dialog carries the detail and the choice, so this is not an error here.
          setCloudFeedback((current) => (
            current[provider] ? { ...current, [provider]: 'Sync paused until you confirm the deletions.' } : current
          ));
          return;
        }
        if (error) {
          setCloudFeedback((current) => {
            const next = { ...current };
            delete next[provider];
            return next;
          });
          onError(error);
          return;
        }
        if (report) {
          setCloudStatuses((current) => markActiveCloudProvider(current, provider));
          setCloudFeedback((current) =>
            current[provider]
              ? { ...current, [provider]: cloudSyncReportSummary(report) }
              : current,
          );
        }
      }),
    ]).then(([completed, failed, synced]) => {
      if (disposed) {
        completed();
        failed();
        synced();
        return;
      }
      unlistenCompleted = completed;
      unlistenFailed = failed;
      unlistenSync = synced;
    }).catch((error) => onError(String(error)));

    return () => {
      disposed = true;
      unlistenCompleted?.();
      unlistenFailed?.();
      unlistenSync?.();
    };
  }, [onError]);

  const cloudStatus = (provider: string) => cloudStatuses.find((status) => status.provider === provider);

  const connectCloud = useCallback(async (provider: string) => {
    setBusy(provider);
    try {
      const start = await api.connectCloudSyncProvider(provider);
      await openUrl(start.auth_url);
    } catch (e) {
      setBusy(null);
      onError(String(e));
    }
  }, [onError]);

  const disconnectCloud = useCallback(async (provider: string) => {
    useMassDeletionRefusalStore.getState().discardPendingRefusal();
    setBusy(provider);
    try {
      const disconnectedStatus = await api.disconnectCloudSyncProvider(provider);
      setCloudStatuses((current) => [
        ...current.filter((status) => status.provider !== provider),
        disconnectedStatus,
      ]);
      setCloudFeedback((current) => {
        const next = { ...current };
        delete next[provider];
        return next;
      });
    } catch (e) { onError(String(e)); }
    finally { setBusy(null); }
  }, [onError]);

  const activateCloud = useCallback(async (provider: string) => {
    // Switching the notebook's sync provider makes any pending mass-deletion refusal stale.
    useMassDeletionRefusalStore.getState().discardPendingRefusal();
    setBusy(provider);
    try {
      const status = await api.activateCloudSyncProvider(provider);
      setCloudStatuses((current) => markActiveCloudProvider(upsertCloudProviderStatus(current, status), provider));
      setCloudFeedback((current) => ({
        ...current,
        [provider]: `${status.display_name} will sync this notebook.`,
      }));
    } catch (e) { onError(String(e)); }
    finally { setBusy(null); }
  }, [onError]);

  return (
    <div className="sv-subpanel">
      <Field label="Sync enabled" hint="When off, edits stay local and no CRDT sidecars are written.">
        <Toggle checked={draft.enabled} onChange={(b) => setDraft({ ...draft, enabled: b })} />
      </Field>
      <Field
        label="Merge strategy"
        hint={(
          <>
            LWW is always available; <a href={LORO_URL} target="_blank" rel="noreferrer">Loro</a> adds character-level text merge (requires the loro build feature).
          </>
        )}
      >
        <select className="sv-input" value={draft.crdt_backend} onChange={(e) => setDraft({ ...draft, crdt_backend: e.target.value })}>
          <option value="lww">Last-writer-wins (LWW)</option>
          <option value="loro">Loro (fine-grained)</option>
        </select>
      </Field>
      <Field label="Conflict marker" hint="Filename marker for conflict copies: {name}.{marker}-{actor}.{ext}.">
        <input className="sv-input" value={draft.conflict_marker} onChange={(e) => setDraft({ ...draft, conflict_marker: e.target.value })} />
      </Field>
      <Field label="External-edit skew (seconds)" hint="Clock-skew guard for detecting edits made outside the app.">
        <SettingsNumberInput field="external_edit_skew_secs" range={SETTING_NUMBER_RANGES.sync.external_edit_skew_secs} value={draft.external_edit_skew_secs} onChange={(n) => setDraft({ ...draft, external_edit_skew_secs: n })} onFieldValidity={reportFieldValidity} />
      </Field>
      {draft.crdt_backend !== 'loro' && (
        <p className="sv-error">
          <a href={LORO_URL} target="_blank" rel="noreferrer">Loro</a> is recommended for concurrent note edits. LWW cloud sync still works, but conflicting note bodies will not merge at character level.
        </p>
      )}
      <SaveBar saving={saving} dirty={dirty} disabled={hasInvalidNumberFields} onSave={commit} />

      <div className="sv-subhead">Cloud Sync</div>
      <p className="sv-hint">Authorize in your browser. Syllepsis stores account tokens in your operating system keychain and syncs readable notebook files to your drive.</p>
      <div className="sv-providers">
        {cloudProviders.map((provider) => {
          const status = cloudStatus(provider.provider);
          return (
            <div key={provider.provider} className="sv-provider">
              <div className="sv-provider-head">
                <span className="sv-provider-name">{provider.display_name}</span>
                <span className={`sv-pill ${status?.active_for_current_book ? 'ok' : status?.connected ? 'warn' : ''}`}>
                  {status?.active_for_current_book ? 'Active' : status?.connected ? 'Connected' : status ? 'Disconnected' : 'Keychain-backed'}
                </span>
              </div>
              <div className="sv-actions">
                <button className="sv-btn" disabled={busy === provider.provider} onClick={() => connectCloud(provider.provider)}>
                  {status?.connected ? 'Reconnect' : 'Authorize / Reauthorize'}
                </button>
                {status?.connected && !status.active_for_current_book && (
                  <button className="sv-btn" disabled={busy === provider.provider} onClick={() => activateCloud(provider.provider)}>
                    Use for this notebook
                  </button>
                )}
                <button
                  className="sv-btn"
                  disabled={dirty || saving || busy === provider.provider || !status?.active_for_current_book}
                  onClick={() => runCloudSync(provider.provider)}
                >
                  Sync now
                </button>
                <button className="sv-btn" disabled={busy === provider.provider} onClick={() => disconnectCloud(provider.provider)}>Disconnect saved</button>
              </div>
              <PendingMassDeletionRefusalBanner
                refusal={pendingRefusals.refusals.find((refusal) => refusal.provider === provider.provider)}
              />
              <ForgetSyncStateButton
                provider={provider.provider}
                displayName={provider.display_name}
                onError={onError}
                onForgotten={pendingRefusals.refresh}
              />
              {dirty && status?.active_for_current_book && (
                <p className="sv-connection-feedback warning">Save sync settings before cloud sync.</p>
              )}
              {status?.connected && !status.active_for_current_book && (
                <p className="sv-connection-feedback warning">Connected on this device, but not used for this notebook.</p>
              )}
              {cloudFeedback[provider.provider] && (
                <p className="sv-connection-feedback success">{cloudFeedback[provider.provider]}</p>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}

// ── Device-local embedding policy ────────────────────────────────────────────────

function DeviceEmbeddingPanel({ value, onSaved, onError }: {
  value: LocalAiDevicePolicy;
  onSaved: (value: LocalAiDevicePolicy) => void;
  onError: (message: string) => void;
}) {
  const { draft, setDraft, dirty, saving, commit } = useSectionDraft(
    value,
    async (policy) => onSaved(await api.updateLocalAiDevicePolicy(policy)),
    (error) => onError(String(error)),
  );
  const { hasInvalidNumberFields, reportFieldValidity } = useNumberFieldErrors();
  return (
    <div className="sv-subpanel">
      <h4 className="sv-subhead">On-device embeddings</h4>
      <p className="sv-hint">
        Synced note vectors remain usable when generation is disabled. Search queries may still
        load the model for one small inference.
      </p>
      <Field label="Generate note embeddings on this device">
        <Toggle
          checked={draft.generate_note_embeddings}
          onChange={(enabled) => setDraft({ ...draft, generate_note_embeddings: enabled })}
        />
      </Field>
      <Field label="Pause note embeddings on battery">
        <Toggle
          checked={draft.pause_note_embeddings_on_battery}
          onChange={(enabled) => setDraft({ ...draft, pause_note_embeddings_on_battery: enabled })}
        />
      </Field>
      <Field label="Embedding idle delay (seconds)">
        <SettingsNumberInput
          field="note_embedding_debounce_seconds"
          range={SETTING_NUMBER_RANGES.localAiDevicePolicy.note_embedding_debounce_seconds}
          value={draft.note_embedding_debounce_seconds}
          onChange={(seconds) => setDraft({ ...draft, note_embedding_debounce_seconds: seconds })}
          onFieldValidity={reportFieldValidity}
        />
      </Field>
      <Field label="Unload model after idle (seconds)">
        <SettingsNumberInput
          field="model_idle_unload_seconds"
          range={SETTING_NUMBER_RANGES.localAiDevicePolicy.model_idle_unload_seconds}
          value={draft.model_idle_unload_seconds}
          onChange={(seconds) => setDraft({ ...draft, model_idle_unload_seconds: seconds })}
          onFieldValidity={reportFieldValidity}
        />
      </Field>
      <SaveBar saving={saving} dirty={dirty} disabled={hasInvalidNumberFields} onSave={commit} />
    </div>
  );
}

// ── Advanced: embedding model ────────────────────────────────────────────────────

function EmbeddingPanel({ value, saveConfig, models, localModelAvailability, onSaved, onError }: {
  value: EmbeddingConfig;
  saveConfig: SaveConfigSection;
  models: ModelManifest[];
  localModelAvailability: LocalModelAvailability | null;
  onSaved: (updated: BookConfig) => void;
  onError: (error: unknown) => void;
}) {
  const { draft, setDraft, dirty, saving, commit } = useSectionDraft(
    value,
    async (embedding) => { onSaved(await saveConfig('embedding', embedding, (expected) => api.updateEmbeddingConfig(embedding, expected))); },
    onError,
  );
  const { hasInvalidNumberFields, reportFieldValidity } = useNumberFieldErrors();
  return (
    <div className="sv-subpanel">
      <h4 className="sv-subhead">Embedding model</h4>
      <Field
        label="Model"
        hint="Changing models invalidates existing vectors. Only fully supported embedding manifests are listed."
      >
        <select
          className="sv-select"
          value={draft.model_id}
          onChange={(event) => setDraft({ ...draft, model_id: event.target.value })}
        >
          {models.map((model) => (
            <option key={model.id} value={model.id}>{model.display_name}</option>
          ))}
        </select>
        <ModelUnavailableNotice availability={localModelAvailability} modelId={draft.model_id} />
      </Field>
      <Field label="MRL dimensions">
        <SettingsNumberInput
          field="matryoshka_dims"
          range={SETTING_NUMBER_RANGES.embedding.matryoshka_dims}
          value={draft.matryoshka_dims ?? 256}
          onChange={(dimensions) => setDraft({ ...draft, matryoshka_dims: dimensions })}
          onFieldValidity={reportFieldValidity}
        />
      </Field>
      <EmbeddingImageFields
        draft={draft}
        model={models.find((model) => model.id === draft.model_id)}
        onChange={setDraft}
        onFieldValidity={reportFieldValidity}
      />
      <SaveBar saving={saving} dirty={dirty} disabled={hasInvalidNumberFields} onSave={commit} />
    </div>
  );
}

// ── Advanced: search tuning ──────────────────────────────────────────────────────

function SearchPanel({ value, saveConfig, onSaved, onError }: {
  value: SearchConfig; saveConfig: SaveConfigSection; onSaved: (updated: BookConfig) => void; onError: (error: unknown) => void;
}) {
  const { draft, setDraft, dirty, saving, commit } = useSectionDraft(
    value,
    async (d) => { onSaved(await saveConfig('search', d, (expected) => api.updateSearchConfig(d, expected))); },
    onError,
  );
  const { hasInvalidNumberFields, reportFieldValidity } = useNumberFieldErrors();
  const set = (patch: Partial<SearchConfig>) => setDraft({ ...draft, ...patch });
  return (
    <div className="sv-subpanel">
      <h4 className="sv-subhead">Search ranking</h4>
      <Field label="RRF constant (k)"><SettingsNumberInput field="rrf_k" range={SETTING_NUMBER_RANGES.search.rrf_k} value={draft.rrf_k} step={1} onChange={(n) => set({ rrf_k: n })} onFieldValidity={reportFieldValidity} /></Field>
      <Field label="Category upweight"><SettingsNumberInput field="category_upweight" range={SETTING_NUMBER_RANGES.search.category_upweight} value={draft.category_upweight} step={0.05} onChange={(n) => set({ category_upweight: n })} onFieldValidity={reportFieldValidity} /></Field>
      <Field label="BM25 k1"><SettingsNumberInput field="bm25_k1" range={SETTING_NUMBER_RANGES.search.bm25_k1} value={draft.bm25_k1} step={0.1} onChange={(n) => set({ bm25_k1: n })} onFieldValidity={reportFieldValidity} /></Field>
      <Field label="BM25 b"><SettingsNumberInput field="bm25_b" range={SETTING_NUMBER_RANGES.search.bm25_b} value={draft.bm25_b} step={0.05} onChange={(n) => set({ bm25_b: n })} onFieldValidity={reportFieldValidity} /></Field>
      <Field label="Result limit"><SettingsNumberInput field="result_limit" range={SETTING_NUMBER_RANGES.search.result_limit} value={draft.result_limit} onChange={(n) => set({ result_limit: n })} onFieldValidity={reportFieldValidity} /></Field>
      <Field label="Related notes limit"><SettingsNumberInput field="related_limit" range={SETTING_NUMBER_RANGES.search.related_limit} value={draft.related_limit} onChange={(n) => set({ related_limit: n })} onFieldValidity={reportFieldValidity} /></Field>
      <Field label="Duplicate similarity"><SettingsNumberInput field="duplicate_similarity" range={SETTING_NUMBER_RANGES.search.duplicate_similarity} value={draft.duplicate_similarity} step={0.01} onChange={(n) => set({ duplicate_similarity: n })} onFieldValidity={reportFieldValidity} /></Field>
      <Field label="Blind-spot similarity"><SettingsNumberInput field="blind_spot_similarity" range={SETTING_NUMBER_RANGES.search.blind_spot_similarity} value={draft.blind_spot_similarity} step={0.01} onChange={(n) => set({ blind_spot_similarity: n })} onFieldValidity={reportFieldValidity} /></Field>
      <Field label="Related notes minimum similarity"><SettingsNumberInput field="related_minimum_similarity" range={SETTING_NUMBER_RANGES.search.related_minimum_similarity} value={draft.related_minimum_similarity} step={0.01} onChange={(n) => set({ related_minimum_similarity: n })} onFieldValidity={reportFieldValidity} /></Field>
      <SaveBar saving={saving} dirty={dirty} disabled={hasInvalidNumberFields} onSave={commit} />
    </div>
  );
}

// ── Advanced: cleanup timing ─────────────────────────────────────────────────────

export function CleanupPanel({ value, saveConfig, onSaved, onError }: {
  value: CleanupConfig; saveConfig: SaveConfigSection; onSaved: (updated: BookConfig) => void; onError: (error: unknown) => void;
}) {
  const { draft, setDraft, dirty, saving, commit } = useSectionDraft(
    value,
    async (d) => { onSaved(await saveConfig('cleanup', d, (expected) => api.updateCleanupConfig(d, expected))); },
    onError,
  );
  const { hasInvalidNumberFields, reportFieldValidity } = useNumberFieldErrors();
  return (
    <div className="sv-subpanel">
      <h4 className="sv-subhead">Cleanup & retention</h4>
      <Field label="Default vanish (days)" hint="Lifespan of a vanishing note set at creation."><SettingsNumberInput field="default_vanish_days" range={SETTING_NUMBER_RANGES.cleanup.default_vanish_days} value={draft.default_vanish_days} onChange={(n) => setDraft({ ...draft, default_vanish_days: n })} onFieldValidity={reportFieldValidity} /></Field>
      <Field label="Deletion delay (days)" hint="Grace period between mark-for-deletion and permanent removal."><SettingsNumberInput field="deletion_delay_days" range={SETTING_NUMBER_RANGES.cleanup.deletion_delay_days} value={draft.deletion_delay_days} onChange={(n) => setDraft({ ...draft, deletion_delay_days: n })} onFieldValidity={reportFieldValidity} /></Field>
      <Field label="Todo archive (days)" hint="How long a done/cancelled todo lingers before archiving."><SettingsNumberInput field="todo_archive_days" range={SETTING_NUMBER_RANGES.cleanup.todo_archive_days} value={draft.todo_archive_days} onChange={(n) => setDraft({ ...draft, todo_archive_days: n })} onFieldValidity={reportFieldValidity} /></Field>
      <SaveBar saving={saving} dirty={dirty} disabled={hasInvalidNumberFields} onSave={commit} />
    </div>
  );
}

// ── Plugins ─────────────────────────────────────────────────────────────────────

function PluginsPanel({ plugins, onPluginInstalled, onPluginsChanged, onError }: {
  plugins: PluginDescriptor[];
  onPluginInstalled: (name: string) => void;
  onPluginsChanged: () => void;
  onError: (m: string) => void;
}) {
  const [installing, setInstalling] = useState(false);
  const [togglingId, setTogglingId] = useState<string | null>(null);

  const addPlugin = useCallback(async () => {
    const selected = await openDialog({
      multiple: false,
      title: 'Select plugin file (.wasm or plugin.json)',
      // Install reads `plugin.json` from the picked file's folder, so either file of the pair works.
      filters: [{ name: 'Plugin (WASM module or manifest)', extensions: ['wasm', 'json'] }],
    });
    if (!selected || typeof selected !== 'string') return;
    setInstalling(true);
    try {
      const name = await api.installUserPlugin(selected);
      onPluginInstalled(name);
    } catch (e) {
      onError(String(e));
    } finally {
      setInstalling(false);
    }
  }, [onPluginInstalled, onError]);

  const togglePlugin = useCallback(async (plugin: PluginDescriptor) => {
    setTogglingId(plugin.id);
    try {
      await api.setPluginEnabled(plugin.id, !plugin.enabled);
      onPluginsChanged();
    } catch (e) {
      onError(String(e));
    } finally {
      setTogglingId(null);
    }
  }, [onPluginsChanged, onError]);

  return (
    <div className="sv-subpanel">
      {plugins.length === 0 ? (
        <div className="sv-plugins">
          <Icon name="extension" size={22} className="sv-plugins-icon" />
          <div>
            <div className="sv-plugins-title">No plugins installed</div>
            <p className="sv-plugins-text">Sandboxed (WASM) extensions add import sources and code-block renderers. Built-in plugins load automatically; install your own with the button below.</p>
          </div>
        </div>
      ) : (
        <div className="sv-plugin-list">
          {plugins.map((plugin) => (
            <div key={plugin.id} className={`sv-plugin-item ${plugin.enabled ? '' : 'sv-plugin-item--disabled'}`}>
              <Icon name={plugin.kind === 'import_source' ? 'upload_file' : 'code'} size={20} className="sv-plugins-icon" />
              <div className="sv-plugin-body">
                <div className="sv-plugin-head">
                  <span className="sv-plugins-title">{plugin.name}</span>
                  <span className="sv-plugin-version">v{plugin.version}</span>
                  <span className="sv-plugin-badge">{plugin.source === 'builtin' ? 'Built-in' : 'User'}</span>
                  <span className="sv-plugin-badge">{plugin.kind === 'import_source' ? 'Import source' : 'Code block'}</span>
                  {!plugin.enabled && <span className="sv-plugin-badge sv-plugin-badge--off">Disabled</span>}
                </div>
                {plugin.description && <p className="sv-plugins-text">{plugin.description}</p>}
                {plugin.kind === 'code_block_renderer' && plugin.languages.length > 0 && (
                  <p className="sv-plugins-text">Languages: {plugin.languages.join(', ')}</p>
                )}
                {plugin.kind === 'import_source' && plugin.import_extensions.length > 0 && (
                  <p className="sv-plugins-text">Files: .{plugin.import_extensions.join(', .')}</p>
                )}
              </div>
              <div className="sv-plugin-actions">
                <Toggle
                  checked={plugin.enabled}
                  onChange={() => togglingId === null && togglePlugin(plugin)}
                />
              </div>
            </div>
          ))}
        </div>
      )}
      <p className="sv-plugins-text">
        Pick the plugin's <code>.wasm</code> module or its <code>plugin.json</code>; both files must sit
        side by side in the same folder.
      </p>
      <div className="sv-savebar">
        <button className="sv-btn sv-btn-primary" onClick={addPlugin} disabled={installing}>
          {installing ? 'Installing…' : 'Add plugin…'}
        </button>
      </div>
    </div>
  );
}

function DeleteBookPanel({
  bookName,
  onDeleted,
  onError,
}: {
  bookName: string;
  /** Resolves once the result has been shown and the book closed. */
  onDeleted: (report: DeleteCurrentBookReport) => Promise<void>;
  onError: (message: string) => void;
}) {
  const [confirmation, setConfirmation] = useState('');
  const [deleting, setDeleting] = useState(false);
  const canDelete = confirmation === bookName;

  const deleteBook = useCallback(async () => {
    if (!canDelete) return;
    setDeleting(true);
    try {
      const report = await api.deleteCurrentBook(bookName);
      await onDeleted(report);
    } catch (e) {
      onError(String(e));
    } finally {
      setDeleting(false);
    }
  }, [bookName, canDelete, onDeleted, onError]);

  return (
    <div className="sv-delete-book">
      <p className="sv-delete-book-warning">
        This permanently deletes the notebook folder from disk and removes it from the launcher.
        Managed cloud data is cleaned up for connected providers associated with this notebook.
      </p>
      <Field
        label="Type notebook name to confirm"
        hint={`Type exactly: ${bookName}`}
      >
        <input
          className="sv-input sv-delete-book-input"
          value={confirmation}
          onChange={(event) => setConfirmation(event.target.value)}
          placeholder={bookName}
          spellCheck={false}
          autoCapitalize="off"
          autoCorrect="off"
        />
      </Field>
      <div className="sv-savebar">
        <button
          className="sv-btn sv-btn-danger"
          onClick={deleteBook}
          disabled={!canDelete || deleting}
        >
          {deleting ? 'Deleting…' : 'Delete notebook'}
        </button>
      </div>
    </div>
  );
}

// ── Local Search API ──────────────────────────────────────────────────────────

function SearchApiPanel({
  status,
  onChanged,
  onError,
}: {
  status: SearchApiStatus;
  onChanged: (s: SearchApiStatus) => void;
  onError: (m: string) => void;
}) {
  const [busy, setBusy] = useState(false);

  const toggle = useCallback(async (enabled: boolean) => {
    setBusy(true);
    try {
      const updated = await api.setSearchApiEnabled(enabled);
      onChanged(updated);
    } catch (e) {
      onError(String(e));
    } finally {
      setBusy(false);
    }
  }, [onChanged, onError]);

  const regenerate = useCallback(async () => {
    setBusy(true);
    try {
      const updated = await api.regenerateSearchApiToken();
      onChanged(updated);
    } catch (e) {
      onError(String(e));
    } finally {
      setBusy(false);
    }
  }, [onChanged, onError]);

  const copy = useCallback(async (text: string) => {
    await navigator.clipboard?.writeText(text).catch(() => undefined);
  }, []);

  const mcpConfig = status.enabled && status.token
    ? JSON.stringify(
        {
          mcpServers: {
            syllepsis: {
              url: status.mcp_url,
              headers: { Authorization: `Bearer ${status.token}` },
            },
          },
        },
        null,
        2,
      )
    : '';

  return (
    <div className="sv-subpanel">
      <p className="sv-hint">
        Exposes Syllepsis search over a localhost-only HTTP server. Read-only. Bind address: 127.0.0.1:{status.port}.
      </p>
      <Field label="Enable API" hint="Starts the server on the port below. Off by default.">
        <Toggle checked={status.enabled} onChange={(v) => { if (!busy) toggle(v); }} />
      </Field>

      {status.enabled && status.token && (
        <>
          <Field label="Bearer token" hint="Required on every request. Treat like a password.">
            <div className="sv-token-row">
              <code className="sv-token">{status.token}</code>
              <button className="sv-btn sv-btn-compact" type="button" onClick={() => copy(status.token!)}>Copy</button>
              <button className="sv-btn sv-btn-compact" type="button" disabled={busy} onClick={regenerate}>Rotate</button>
            </div>
          </Field>

          <Field label="REST base URL" hint="All /api/* routes require the bearer token.">
            <div className="sv-token-row">
              <code className="sv-token">{status.rest_url}</code>
              <button className="sv-btn sv-btn-compact" type="button" onClick={() => copy(status.rest_url)}>Copy</button>
            </div>
          </Field>

          <Field label="MCP endpoint" hint="JSON-RPC 2.0 — tools: search, get_note, recent_notes, core_notes, notes_by_category.">
            <div className="sv-token-row">
              <code className="sv-token">{status.mcp_url}</code>
              <button className="sv-btn sv-btn-compact" type="button" onClick={() => copy(status.mcp_url)}>Copy</button>
            </div>
          </Field>

          <Field label="MCP client config" hint="Paste into your MCP client (Claude Desktop, Cursor, etc.).">
            <div className="sv-token-row">
              <code className="sv-token sv-token-pre">{mcpConfig}</code>
              <button className="sv-btn sv-btn-compact" type="button" onClick={() => copy(mcpConfig)}>Copy</button>
            </div>
          </Field>
        </>
      )}
    </div>
  );
}
