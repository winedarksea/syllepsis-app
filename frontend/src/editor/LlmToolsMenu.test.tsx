import { beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { LlmToolsMenu } from './LlmToolsMenu';
import { answerConfirmDialog, renderConfirmDialogHost } from '../components/confirmDialogTestHelpers';
import type { QueuedLlmJobRequest } from '../types';

const mocks = vi.hoisted(() => ({
  listCloudLlmProviderModels: vi.fn(async () => [{ id: 'gpt-5.4-mini' }]),
  llmRouteStatuses: vi.fn(async () => [
    {
      task: 'rewrite', provider: 'local', model: 'gemma', execution_mode: 'local', available: true,
    },
    {
      task: 'summarize', provider: 'local', model: 'gemma', execution_mode: 'local', available: true,
    },
  ]),
  enqueueLlmJob: vi.fn(async () => ({
    job_id: 'job-1',
    status: 'queued',
    target_note_id: 'note-1',
    task: 'rewrite',
    proposal: null,
    error: null,
  })),
}));

vi.mock('../lib/api', () => ({
  api: {
    llmRouteStatuses: mocks.llmRouteStatuses,
    cloudLlmProviderDescriptors: vi.fn(async () => [
      {
        provider: 'openai_compatible',
        display_name: 'OpenAI-compatible',
        base_url_required: true,
      },
    ]),
    listCloudLlmProviderModels: mocks.listCloudLlmProviderModels,
    localModelAvailability: vi.fn(async () => null),
    listStyleCards: vi.fn(async () => [
      {
        id: 'style-1',
        version: 1,
        name: 'Plainspoken',
        short_description: 'Direct prose',
        verbosity: 'succinct',
        perspective: 'second_person',
        reading_level: 'accessible',
        voice: 'active',
        patterns: [],
        exemplars: [],
        source_urls: [],
      },
    ]),
    enqueueLlmJob: mocks.enqueueLlmJob,
  },
}));

vi.mock('../components/Icon', () => ({
  Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span>,
}));

function lastQueuedRequest(): QueuedLlmJobRequest {
  const calls = mocks.enqueueLlmJob.mock.calls as unknown as Array<[QueuedLlmJobRequest]>;
  return calls[calls.length - 1]![0];
}

function renderDialog() {
  return render(<LlmToolsMenu noteId="note-1" open onClose={vi.fn()} />);
}

describe('LlmToolsMenu', () => {
  beforeEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it('offers no option to skip storing the result as commentary', async () => {
    renderDialog();
    await screen.findByRole('combobox', { name: 'Tool' });

    expect(screen.queryByRole('checkbox')).toBeNull();
    expect(screen.getByText(/commentary proposals to review/i)).toBeTruthy();
  });

  it('shows an actionable status when the default cloud route is not ready', async () => {
    mocks.llmRouteStatuses.mockResolvedValueOnce([
      {
        task: 'summarize', provider: 'openai_compatible', model: 'gpt-test',
        execution_mode: 'cloud', available: false,
      },
    ]);
    renderDialog();

    expect(await screen.findByText(/the selected cloud provider needs setup/i)).toBeTruthy();
    expect((screen.getByRole('button', { name: /queue job/i }) as HTMLButtonElement).disabled).toBe(true);
  });

  it('distinguishes an availability lookup failure from its loading state', async () => {
    mocks.llmRouteStatuses.mockRejectedValueOnce(new Error('lookup failed'));
    renderDialog();

    expect(screen.getByText('Checking AI availability…')).toBeTruthy();
    expect(await screen.findByText(/could not check AI availability/i)).toBeTruthy();
    expect((screen.getByRole('button', { name: /queue job/i }) as HTMLButtonElement).disabled).toBe(true);
  });

  it('serializes rewrite options into a queued job request', async () => {
    renderDialog();
    const toolSelect = await screen.findByRole('combobox', { name: 'Tool' });
    fireEvent.change(toolSelect, { target: { value: 'rewrite' } });

    fireEvent.change(screen.getByLabelText(/^Mode$/), { target: { value: 'simplify' } });
    fireEvent.change(screen.getByLabelText(/style card/i), { target: { value: 'style-1' } });
    fireEvent.change(screen.getByPlaceholderText(/additional one-run style notes/i), {
      target: { value: 'Use shorter paragraphs.' },
    });

    fireEvent.click(screen.getByRole('button', { name: /queue job/i }));

    await waitFor(() => expect(mocks.enqueueLlmJob).toHaveBeenCalledTimes(1));
    expect(mocks.enqueueLlmJob).toHaveBeenCalledWith({
      target_note_id: 'note-1',
      task: 'rewrite',
      model_override: null,
      style_card_id: 'style-1',
      style_overrides: [
        'verbosity: succinct',
        'perspective: second_person',
        'reading_level: accessible',
        'voice: active',
        'Use shorter paragraphs.',
      ].join('\n'),
      summary_variant: 'plain',
      rewrite_mode: 'simplify',
    });
  });

  it('offers the simplify mode for rewrite only, not for generate from summary', async () => {
    renderDialog();
    const toolSelect = await screen.findByRole('combobox', { name: 'Tool' });
    fireEvent.change(toolSelect, { target: { value: 'generate_from_summary' } });

    expect(screen.queryByLabelText(/^Mode$/)).toBeNull();
    expect(screen.getByLabelText(/style card/i)).toBeTruthy();
  });

  it('serializes a selected cloud model override into a queued job request', async () => {
    renderDialog();
    await screen.findByRole('combobox', { name: 'Tool' });
    fireEvent.change(screen.getByLabelText(/provider override/i), {
      target: { value: 'openai_compatible' },
    });

    const modelSelect = await screen.findByRole('combobox', { name: /^model$/i });
    await waitFor(() => expect(mocks.listCloudLlmProviderModels).toHaveBeenCalledWith('openai_compatible'));
    await screen.findByText('gpt-5.4-mini');
    fireEvent.change(modelSelect, { target: { value: 'gpt-5.4-mini' } });

    fireEvent.click(screen.getByRole('button', { name: /queue job/i }));

    await waitFor(() => expect(mocks.enqueueLlmJob).toHaveBeenCalledTimes(1));
    expect(lastQueuedRequest().model_override).toEqual({
      provider: 'openai_compatible',
      model: 'gpt-5.4-mini',
    });
  });

  it('serializes a custom cloud model override into a queued job request', async () => {
    renderDialog();
    await screen.findByRole('combobox', { name: 'Tool' });
    fireEvent.change(screen.getByLabelText(/provider override/i), {
      target: { value: 'openai_compatible' },
    });

    const modelSelect = await screen.findByRole('combobox', { name: /^model$/i });
    await screen.findByText('Custom model...');
    fireEvent.change(modelSelect, { target: { value: '__custom_model__' } });
    fireEvent.change(screen.getByPlaceholderText(/model name/i), {
      target: { value: 'gpt-5.4-lab' },
    });

    fireEvent.click(screen.getByRole('button', { name: /queue job/i }));

    await waitFor(() => expect(mocks.enqueueLlmJob).toHaveBeenCalledTimes(1));
    expect(lastQueuedRequest().model_override).toEqual({
      provider: 'openai_compatible',
      model: 'gpt-5.4-lab',
    });
  });
});

describe('LlmToolsMenu dismissal', () => {
  beforeEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it('ignores Escape and backdrop clicks while a job is being queued, and closes on Escape otherwise', async () => {
    let finishEnqueue: () => void = () => {};
    mocks.enqueueLlmJob.mockImplementationOnce(() => new Promise((resolve) => {
      finishEnqueue = () => resolve({
        job_id: 'job-1', status: 'queued', target_note_id: 'note-1', task: 'summarize', proposal: null, error: null,
      });
    }));
    const onClose = vi.fn();
    render(<LlmToolsMenu noteId="note-1" open onClose={onClose} />);
    const queueButton = screen.getByRole('button', { name: /queue job/i }) as HTMLButtonElement;
    await waitFor(() => expect(queueButton.disabled).toBe(false));

    fireEvent.click(queueButton);
    const dialog = screen.getByRole('dialog', { name: 'Run tool' });
    await screen.findByRole('button', { name: 'Queueing...' });
    fireEvent.keyDown(dialog, { key: 'Escape' });
    fireEvent.click(dialog.parentElement!);
    expect(onClose).not.toHaveBeenCalled();

    finishEnqueue();
    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
  });

  it('closes on Escape when idle', async () => {
    const onClose = vi.fn();
    render(<LlmToolsMenu noteId="note-1" open onClose={onClose} />);
    fireEvent.keyDown(await screen.findByRole('dialog', { name: 'Run tool' }), { key: 'Escape' });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it('asks before Escape discards typed style notes', async () => {
    renderConfirmDialogHost();
    const onClose = vi.fn();
    render(<LlmToolsMenu noteId="note-1" open onClose={onClose} />);
    fireEvent.change(await screen.findByRole('combobox', { name: 'Tool' }), { target: { value: 'rewrite' } });
    fireEvent.change(screen.getByPlaceholderText(/additional one-run style notes/i), { target: { value: 'Shorter.' } });

    fireEvent.keyDown(screen.getByRole('dialog', { name: 'Run tool' }), { key: 'Escape' });
    expect(await answerConfirmDialog(false)).toBe('Discard the style notes you typed?');
    expect(onClose).not.toHaveBeenCalled();
  });
});
