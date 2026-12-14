import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { LlmPromptsPanel } from './LlmPromptsPanel';
import type { SaveConfigSection } from './useBookConfig';
import type { BookConfig, LlmConfig } from '../../types';

const DEFAULT_SUMMARIZE_PROMPT = 'You are a concise editor.';
const DEFAULT_FACT_CHECK_PROMPT = 'You are a careful fact-checker. Respond ONLY in YAML.';

const mocks = vi.hoisted(() => ({
  llmDefaultPrompts: vi.fn(),
  updateLlmConfig: vi.fn(async (llm: LlmConfig) => ({ llm }) as unknown as BookConfig),
}));

vi.mock('../../lib/api', () => ({
  api: { llmDefaultPrompts: mocks.llmDefaultPrompts, updateLlmConfig: mocks.updateLlmConfig },
}));

const localRef = { provider: 'local', model: 'gemma-4-e2b' };

function llmConfig(prompt_overrides?: LlmConfig['prompt_overrides']): LlmConfig {
  return {
    enabled: true,
    provider: 'local',
    local_model: 'gemma-4-e2b',
    max_new_tokens: 512,
    auto_accept: false,
    routing: {
      summarize: localRef, fact_check: localRef, devils_advocate: localRef, grammar: localRef,
      category_suggest: localRef, rewrite: localRef, import_split: localRef,
    },
    category_reply_limits: { max_words_per_category: 4, max_chars_per_category: 40 },
    local_job_timeout_seconds: 600,
    unify_max_input_chars: 24000,
    ...(prompt_overrides ? { prompt_overrides } : {}),
  };
}

// Stands in for `useBookConfig`'s queue: sends straight away with a fixed expectation.
const saveConfig: SaveConfigSection = (_section, _draft, send) =>
  send({ expectedBookId: 'book-1', expectedConfigRevision: 'rev-1' });

function renderPanel(llm: LlmConfig) {
  return render(<LlmPromptsPanel llm={llm} saveConfig={saveConfig} onSaved={vi.fn()} onError={vi.fn()} />);
}

function savedLlm(callIndex: number): LlmConfig {
  return mocks.updateLlmConfig.mock.calls[callIndex][0];
}

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe('LlmPromptsPanel', () => {
  it('saves an edited prompt as an override, marks it Modified, and restores the default', async () => {
    mocks.llmDefaultPrompts.mockResolvedValue({
      summarize: DEFAULT_SUMMARIZE_PROMPT,
      fact_check: DEFAULT_FACT_CHECK_PROMPT,
    });
    const view = renderPanel(llmConfig());

    const summarize = await screen.findByLabelText<HTMLTextAreaElement>('Summarize prompt');
    expect(summarize.value).toBe(DEFAULT_SUMMARIZE_PROMPT);
    expect(screen.queryByText('Modified')).toBeNull();
    // Only fact-check has a reply format to warn about; an untouched prompt shows no buttons.
    expect(screen.getAllByRole('note', { hidden: true }).map((note) => note.textContent))
      .toEqual([expect.stringContaining('assessment:')]);
    expect(screen.queryByRole('button', { name: 'Save', hidden: true })).toBeNull();
    expect(screen.queryByRole('button', { name: /Restore default/, hidden: true })).toBeNull();

    fireEvent.change(summarize, { target: { value: 'Summarize as a haiku.' } });
    expect(screen.getByText('Unsaved')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Save', hidden: true }));
    await waitFor(() => expect(mocks.updateLlmConfig).toHaveBeenCalledTimes(1));
    const afterEdit = savedLlm(0);
    expect(afterEdit.prompt_overrides).toEqual({ summarize: 'Summarize as a haiku.' });
    // Fields the AI defaults panel owns are sent back unchanged.
    expect(afterEdit.max_new_tokens).toBe(512);
    expect(afterEdit.routing.import_split).toEqual(localRef);

    view.rerender(
      <LlmPromptsPanel llm={afterEdit} saveConfig={saveConfig} onSaved={vi.fn()} onError={vi.fn()} />,
    );
    await waitFor(() => expect(screen.getByText('Modified')).toBeTruthy());
    expect(screen.getByLabelText<HTMLTextAreaElement>('Summarize prompt').value).toBe('Summarize as a haiku.');

    // Restore default only refills the box: the custom prompt is gone only once the user saves.
    fireEvent.click(screen.getByRole('button', { name: /Restore default/, hidden: true }));
    expect(screen.getByLabelText<HTMLTextAreaElement>('Summarize prompt').value).toBe(DEFAULT_SUMMARIZE_PROMPT);
    expect(mocks.updateLlmConfig).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole('button', { name: 'Save', hidden: true }));
    await waitFor(() => expect(mocks.updateLlmConfig).toHaveBeenCalledTimes(2));
    const afterRestore = savedLlm(1);
    expect(afterRestore.prompt_overrides).toEqual({});

    view.rerender(
      <LlmPromptsPanel llm={afterRestore} saveConfig={saveConfig} onSaved={vi.fn()} onError={vi.fn()} />,
    );
    await waitFor(() => expect(screen.queryByText('Modified')).toBeNull());
    expect(screen.getByLabelText<HTMLTextAreaElement>('Summarize prompt').value).toBe(DEFAULT_SUMMARIZE_PROMPT);
  });

  it('Discard returns the box to the stored prompt without saving', async () => {
    mocks.llmDefaultPrompts.mockResolvedValue({ summarize: DEFAULT_SUMMARIZE_PROMPT });
    renderPanel(llmConfig({ summarize: 'My custom prompt.' }));

    const summarize = await screen.findByLabelText<HTMLTextAreaElement>('Summarize prompt');
    fireEvent.change(summarize, { target: { value: 'Half-typed edit' } });
    fireEvent.click(screen.getByRole('button', { name: 'Discard', hidden: true }));
    expect(summarize.value).toBe('My custom prompt.');
    expect(screen.queryByText('Unsaved')).toBeNull();
    expect(mocks.updateLlmConfig).not.toHaveBeenCalled();
  });

  it('saving the default text or a blank box stores no override', async () => {
    mocks.llmDefaultPrompts.mockResolvedValue({ fact_check: DEFAULT_FACT_CHECK_PROMPT });
    renderPanel(llmConfig({ fact_check: 'Old custom prompt.' }));

    const factCheck = await screen.findByLabelText<HTMLTextAreaElement>('Fact-check prompt');
    expect(factCheck.value).toBe('Old custom prompt.');
    fireEvent.change(factCheck, { target: { value: '   ' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save', hidden: true }));
    await waitFor(() => expect(mocks.updateLlmConfig).toHaveBeenCalledTimes(1));
    expect(savedLlm(0).prompt_overrides).toEqual({});
  });
});
