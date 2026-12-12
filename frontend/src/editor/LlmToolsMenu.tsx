// Queued AI writing tools. The editor only enqueues work; completed results are reviewed from the
// app-level job tray so the user can navigate away while local/cloud inference runs.

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api } from '../lib/api';
import { useStore } from '../lib/store';
import { CloudLlmModelPicker } from '../components/CloudLlmModelPicker';
import { Dialog } from '../components/Dialog';
import { Icon } from '../components/Icon';
import { useDiscardGuardedClose } from '../components/useDiscardGuardedClose';
import { LOCAL_PROVIDER, llmRouteSummary } from '../lib/llmRouteSummary';
import type {
  CloudLlmProviderDescriptor, LlmRouteStatus, LlmTask, LocalModelAvailability, ModelRef, QueuedLlmJobResult,
  RewriteMode, StyleCard, StylePerspective, StyleReadingLevel, StyleVerbosity, StyleVoice,
  SummaryVariant,
} from '../types';

const BUNDLED_LOCAL_MODEL = 'gemma-4-e2b';
const DISCARD_STYLE_NOTES_MESSAGE = 'Discard the style notes you typed?';

type RouteLookup = 'checking' | 'loaded' | 'failed';

const TASKS: { task: LlmTask; label: string }[] = [
  { task: 'summarize', label: 'Generate summary' },
  { task: 'generate_from_summary', label: 'Generate from summary' },
  { task: 'grammar', label: 'Fix grammar & clarity' },
  { task: 'rewrite', label: 'Rewrite body' },
  { task: 'category_suggest', label: 'Suggest categories' },
  { task: 'fact_check', label: 'Fact-check' },
  { task: 'devils_advocate', label: "Devil's advocate" },
];

const VERBOSITIES: StyleVerbosity[] = ['succinct', 'standard', 'expansive'];
const PERSPECTIVES: StylePerspective[] = [
  'first_person_singular', 'first_person_plural', 'first_person_soliloquy',
  'second_person', 'third_person_objective', 'third_person_omniscient', 'third_person_limited',
];
const READING_LEVELS: StyleReadingLevel[] = ['elementary', 'accessible', 'advanced', 'expert'];
const VOICES: StyleVoice[] = ['active', 'passive'];

function humanize(s: string) {
  return s.replace(/_/g, ' ').replace(/\b\w/g, (c) => c.toUpperCase());
}

interface Props {
  noteId: string;
  open: boolean;
  onClose: () => void;
  returnFocus?: () => void;
  onQueued?: (job: QueuedLlmJobResult) => void;
}

export function LlmToolsMenu({ noteId, open, onClose, returnFocus, onQueued }: Props) {
  // Wakes the job tray's gated poller, which stays idle while no job is in flight.
  const notifyLlmJobSubmitted = useStore((state) => state.notifyLlmJobSubmitted);
  const taskSelectRef = useRef<HTMLSelectElement>(null);
  const wasOpen = useRef(false);
  const [routes, setRoutes] = useState<LlmRouteStatus[]>([]);
  const [routeLookup, setRouteLookup] = useState<RouteLookup>('checking');
  const [descriptors, setDescriptors] = useState<CloudLlmProviderDescriptor[]>([]);
  const [styleCards, setStyleCards] = useState<StyleCard[]>([]);
  const [task, setTask] = useState<LlmTask>('summarize');

  // Provider override: '' = use route default
  const [overrideProvider, setOverrideProvider] = useState('');
  const [overrideModel, setOverrideModel] = useState('');

  const [summaryVariant, setSummaryVariant] = useState<SummaryVariant>('plain');
  const [rewriteMode, setRewriteMode] = useState<RewriteMode>('standard');
  const [styleCardId, setStyleCardId] = useState('');

  // Structured style overrides (seeded from selected card)
  const [overrideVerbosity, setOverrideVerbosity] = useState<StyleVerbosity | ''>('');
  const [overridePerspective, setOverridePerspective] = useState<StylePerspective | ''>('');
  const [overrideReadingLevel, setOverrideReadingLevel] = useState<StyleReadingLevel | ''>('');
  const [overrideVoice, setOverrideVoice] = useState<StyleVoice | ''>('');
  const [overrideNotes, setOverrideNotes] = useState('');

  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [localModelAvailability, setLocalModelAvailability] = useState<LocalModelAvailability | null>(null);

  // The Dialog restores focus to whatever was focused before it opened; callers whose opener
  // can unmount (an overflow menu item) point focus somewhere stable instead.
  useEffect(() => {
    if (open) {
      wasOpen.current = true;
    } else if (wasOpen.current) {
      wasOpen.current = false;
      returnFocus?.();
    }
  }, [open, returnFocus]);

  useEffect(() => {
    if (!open) return;
    let active = true;
    api.llmRouteStatuses()
      .then((nextRoutes) => {
        if (!active) return;
        setRoutes(nextRoutes);
        setRouteLookup('loaded');
      })
      .catch(() => { if (active) setRouteLookup('failed'); });
    api.cloudLlmProviderDescriptors().then(setDescriptors).catch(() => setDescriptors([]));
    api.listStyleCards().then(setStyleCards).catch(() => setStyleCards([]));
    api.localModelAvailability().then(setLocalModelAvailability).catch(() => setLocalModelAvailability(null));
    return () => { active = false; };
  }, [open]);

  // Clear the previous lookup before the dialog is reopened with a different book configuration.
  if (!open && routeLookup !== 'checking') setRouteLookup('checking');

  const route = useMemo(
    () => routes.find((candidate) => candidate.task === task) ?? null,
    [routes, task],
  );

  const modelOverride: ModelRef | null = useMemo(() => {
    if (!overrideProvider) return null;
    return {
      provider: overrideProvider,
      model: overrideProvider === LOCAL_PROVIDER
        ? route?.provider === LOCAL_PROVIDER ? route.model : BUNDLED_LOCAL_MODEL
        : overrideModel.trim(),
    };
  }, [overrideProvider, overrideModel, route]);

  const displayModel = modelOverride ?? (route ? { provider: route.provider, model: route.model } : null);
  const supportsSummaryOptions = task === 'summarize';
  const supportsStyleOptions = task === 'rewrite' || task === 'generate_from_summary';
  // Simplify trims an existing body; Generate writes a new one, so the mode does not apply.
  const supportsRewriteMode = task === 'rewrite';
  const feedback = routeLookup === 'loaded'
    ? llmRouteSummary(route, localModelAvailability, modelOverride)
    : routeLookup === 'checking'
      ? { message: 'Checking AI availability…', warning: false, blocksQueue: true }
      : { message: 'Could not check AI availability. Reopen AI Tools to try again.', warning: true, blocksQueue: true };
  const canQueue = !busy && !feedback.blocksQueue;

  // Seed structured overrides when the selected card changes
  useEffect(() => {
    if (!styleCardId) {
      setOverrideVerbosity('');
      setOverridePerspective('');
      setOverrideReadingLevel('');
      setOverrideVoice('');
      return;
    }
    const card = styleCards.find((c) => c.id === styleCardId);
    if (card) {
      // Stored cards carry plain strings (StyleCardEntry); the editor only ever writes these unions.
      setOverrideVerbosity(card.verbosity as StyleVerbosity);
      setOverridePerspective(card.perspective as StylePerspective);
      setOverrideReadingLevel(card.reading_level as StyleReadingLevel);
      setOverrideVoice(card.voice as StyleVoice);
    }
  }, [styleCardId, styleCards]);

  const enqueue = useCallback(async () => {
    setBusy(true);
    setError(null);
    try {
      const parts: string[] = [];
      if (overrideVerbosity) parts.push(`verbosity: ${overrideVerbosity}`);
      if (overridePerspective) parts.push(`perspective: ${overridePerspective}`);
      if (overrideReadingLevel) parts.push(`reading_level: ${overrideReadingLevel}`);
      if (overrideVoice) parts.push(`voice: ${overrideVoice}`);
      if (overrideNotes.trim()) parts.push(overrideNotes.trim());
      const styleOverrides = parts.length > 0 ? parts.join('\n') : null;
      const job = await api.enqueueLlmJob({
        target_note_id: noteId,
        task,
        model_override: modelOverride,
        style_card_id: supportsStyleOptions && styleCardId ? styleCardId : null,
        style_overrides: supportsStyleOptions ? styleOverrides : null,
        summary_variant: supportsSummaryOptions ? summaryVariant : 'plain',
        rewrite_mode: supportsRewriteMode ? rewriteMode : 'standard',
      });
      onQueued?.(job);
      notifyLlmJobSubmitted();
      onClose();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }, [
    modelOverride,
    noteId,
    onClose,
    notifyLlmJobSubmitted,
    onQueued,
    overrideNotes,
    overridePerspective,
    overrideReadingLevel,
    overrideVerbosity,
    overrideVoice,
    rewriteMode,
    styleCardId,
    summaryVariant,
    supportsRewriteMode,
    supportsStyleOptions,
    supportsSummaryOptions,
    task,
  ]);

  // Closing never cancels a queued job, but mid-enqueue the dialog stays up so the outcome (or
  // its error) is seen. Typed style notes are the only input worth asking about.
  const closeUnlessStyleNotesTyped = useDiscardGuardedClose({
    // Not gated on the current task: notes typed under a style task survive a switch to another.
    hasUnsavedInput: overrideNotes.trim() !== '',
    onClose,
    discardMessage: DISCARD_STYLE_NOTES_MESSAGE,
  });

  return (
    <Dialog
      open={open}
      onClose={closeUnlessStyleNotesTyped}
      dismissible={!busy}
      title="Run tool"
      className="llm-tool-dialog"
      initialFocusRef={taskSelectRef}
      actions={<>
        <button className="btn" onClick={closeUnlessStyleNotesTyped} disabled={busy}>
          Cancel
        </button>
        <button className="btn btn--primary" onClick={enqueue} disabled={!canQueue}>
          {busy ? 'Queueing...' : 'Queue job'}
        </button>
      </>}
    >
      {displayModel && (
        <span className="llm-modal-model">{displayModel.provider}/{displayModel.model}</span>
      )}
      {error && <div className="llm-tools-error inline" onClick={() => setError(null)}>{error}</div>}
      <label className="llm-tool-field">
        <span>Tool</span>
        <select ref={taskSelectRef} value={task} onChange={(event) => setTask(event.target.value as LlmTask)}>
          {TASKS.map((candidate) => (
            <option key={candidate.task} value={candidate.task}>{candidate.label}</option>
          ))}
        </select>
      </label>
      <label className="llm-tool-field">
        <span>Provider override</span>
        <select
          value={overrideProvider}
          onChange={(e) => { setOverrideProvider(e.target.value); setOverrideModel(''); }}
        >
          <option value="">Use route default</option>
          <option value={LOCAL_PROVIDER}>Local (bundled)</option>
          {descriptors.map((d) => (
            <option key={d.provider} value={d.provider}>{d.display_name}</option>
          ))}
        </select>
      </label>
      {overrideProvider && overrideProvider !== LOCAL_PROVIDER && (
        <label className="llm-tool-field">
          <span>Model</span>
          <CloudLlmModelPicker
            key={overrideProvider}
            provider={overrideProvider}
            value={overrideModel}
            onChange={setOverrideModel}
            modelPlaceholder="model name"
          />
        </label>
      )}
      <div className={`llm-route-feedback${feedback.warning ? ' is-unavailable' : ''}`} role="status">
        {feedback.warning && <Icon name="warning" size={18} className="llm-route-warning-icon" />}
        <span>{feedback.message}</span>
      </div>

      {supportsSummaryOptions && (
        <label className="llm-tool-field">
          <span>Summary format</span>
          <select value={summaryVariant} onChange={(event) => setSummaryVariant(event.target.value as SummaryVariant)}>
            <option value="plain">Plain</option>
            <option value="mnemonic">Mnemonic</option>
            <option value="acrostic">Acrostic</option>
          </select>
        </label>
      )}

      {supportsStyleOptions && (
        <>
          {supportsRewriteMode && (
            <label className="llm-tool-field">
              <span>Mode</span>
              <select value={rewriteMode} onChange={(event) => setRewriteMode(event.target.value as RewriteMode)}>
                <option value="standard">Standard</option>
                <option value="simplify">Simplify</option>
              </select>
            </label>
          )}
          <label className="llm-tool-field">
            <span>Style card</span>
            <select value={styleCardId} onChange={(event) => setStyleCardId(event.target.value)}>
              <option value="">No style card</option>
              {styleCards.map((card) => (
                <option key={card.id} value={card.id}>{card.name}</option>
              ))}
            </select>
          </label>
          <div className="llm-tool-overrides">
            <span className="llm-tool-overrides-label">Style overrides</span>
            <div className="llm-tool-overrides-grid">
              <label className="llm-tool-field">
                <span>Verbosity</span>
                <select value={overrideVerbosity} onChange={(e) => setOverrideVerbosity(e.target.value as StyleVerbosity | '')}>
                  <option value="">Card default</option>
                  {VERBOSITIES.map((v) => <option key={v} value={v}>{humanize(v)}</option>)}
                </select>
              </label>
              <label className="llm-tool-field">
                <span>Perspective</span>
                <select value={overridePerspective} onChange={(e) => setOverridePerspective(e.target.value as StylePerspective | '')}>
                  <option value="">Card default</option>
                  {PERSPECTIVES.map((p) => <option key={p} value={p}>{humanize(p)}</option>)}
                </select>
              </label>
              <label className="llm-tool-field">
                <span>Reading level</span>
                <select value={overrideReadingLevel} onChange={(e) => setOverrideReadingLevel(e.target.value as StyleReadingLevel | '')}>
                  <option value="">Card default</option>
                  {READING_LEVELS.map((r) => <option key={r} value={r}>{humanize(r)}</option>)}
                </select>
              </label>
              <label className="llm-tool-field">
                <span>Voice</span>
                <select value={overrideVoice} onChange={(e) => setOverrideVoice(e.target.value as StyleVoice | '')}>
                  <option value="">Card default</option>
                  {VOICES.map((v) => <option key={v} value={v}>{humanize(v)}</option>)}
                </select>
              </label>
            </div>
            <textarea
              className="llm-tool-override-notes"
              value={overrideNotes}
              onChange={(e) => setOverrideNotes(e.target.value)}
              rows={2}
              placeholder="Additional one-run style notes…"
            />
          </div>
        </>
      )}

      <p className="llm-route-summary">Results arrive as commentary proposals to review.</p>
    </Dialog>
  );
}
