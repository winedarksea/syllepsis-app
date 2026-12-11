import { useState } from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { EmbeddingImageFields } from './EmbeddingImageFields';
import type { EmbeddingConfig, ModelManifest } from '../../types';

const visionModel: ModelManifest = {
  id: 'embeddinggemma-2',
  display_name: 'EmbeddingGemma 2',
  repo: 'example/embeddinggemma-2',
  revision: 'main',
  kind: 'embedding',
  quantization: 'fp16',
  files: [],
  hidden_size: 768,
  max_context_tokens: 8192,
  min_ram_mb: 1024,
  full_tier_min_ram_mb: null,
  preferred_execution_providers: [],
  pooling: 'mean',
  query_instruction: null,
  document_instruction: null,
  embedding_output_name: null,
  vision: {
    allowed_soft_token_budgets: [70, 140, 280, 560, 1120],
    vision_output_name: 'image_features',
    image_features_input_name: 'image_features',
  },
};

const textOnlyModel: ModelManifest = {
  ...visionModel,
  id: 'embeddinggemma-300m',
  display_name: 'EmbeddingGemma 300M',
  max_context_tokens: 2048,
  vision: null,
};

function embeddingDraft(): EmbeddingConfig {
  return {
    chunk_token_limit: 512,
    chunk_overlap_tokens: 64,
    dimensions: 768,
    model_id: 'embeddinggemma-2',
    matryoshka_dims: null,
    max_document_tokens: 2048,
    passages: {
      min_passage_words: 25,
      max_passage_words: 220,
      max_passages_per_note: 64,
      passage_batch_size: 8,
    },
    images: { enabled: true, soft_token_budget: 280, max_decoded_megapixels: 40 },
  };
}

/** Holds the draft like the real panel does, so a toggle re-renders with the new value. */
function StatefulFields({ initial, model, onDraftChange }: {
  initial: EmbeddingConfig;
  model: ModelManifest | undefined;
  onDraftChange: (next: EmbeddingConfig) => void;
}) {
  const [draft, setDraft] = useState(initial);
  return (
    <EmbeddingImageFields
      draft={draft}
      model={model}
      onChange={(next) => {
        setDraft(next);
        onDraftChange(next);
      }}
      onFieldValidity={vi.fn()}
    />
  );
}

/** The input sitting in the settings row whose label reads `label`. */
function fieldInput(label: string): HTMLInputElement {
  const row = screen.getByText(label).closest('.sv-field');
  if (!row) throw new Error(`no settings row for ${label}`);
  return row.querySelector('input') as HTMLInputElement;
}

describe('EmbeddingImageFields', () => {
  beforeEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it('lists every vision budget and marks 280 as the default', () => {
    render(
      <StatefulFields initial={embeddingDraft()} model={visionModel} onDraftChange={vi.fn()} />,
    );

    const select = screen.getByRole('combobox', { name: 'Image detail' }) as HTMLSelectElement;
    const optionLabels = Array.from(select.options).map((option) => option.textContent);
    expect(optionLabels).toEqual(['70', '140', '280 (default)', '560', '1120']);
    expect(select.value).toBe('280');
  });

  it('reports the chosen soft_token_budget through onChange', () => {
    const onDraftChange = vi.fn();
    render(
      <StatefulFields initial={embeddingDraft()} model={visionModel} onDraftChange={onDraftChange} />,
    );

    fireEvent.change(screen.getByRole('combobox', { name: 'Image detail' }), {
      target: { value: '560' },
    });

    expect(onDraftChange).toHaveBeenCalledTimes(1);
    expect(onDraftChange.mock.calls[0][0].images).toEqual({
      enabled: true,
      soft_token_budget: 560,
      max_decoded_megapixels: 40,
    });
  });

  it('hides the budget select when images are turned off', () => {
    const onDraftChange = vi.fn();
    render(
      <StatefulFields initial={embeddingDraft()} model={visionModel} onDraftChange={onDraftChange} />,
    );
    expect(screen.getByRole('combobox', { name: 'Image detail' })).toBeTruthy();

    const toggle = screen.getByRole('switch');
    expect(toggle.getAttribute('aria-checked')).toBe('true');
    fireEvent.click(toggle);

    expect(onDraftChange.mock.calls[0][0].images.enabled).toBe(false);
    expect(toggle.getAttribute('aria-checked')).toBe('false');
    expect(screen.queryByRole('combobox', { name: 'Image detail' })).toBeNull();
  });

  it('says the model embeds text only and offers no image controls for a manifest without vision', () => {
    render(
      <StatefulFields initial={embeddingDraft()} model={textOnlyModel} onDraftChange={vi.fn()} />,
    );

    expect(screen.getByText('This model embeds text only; images are not searched by content.')).toBeTruthy();
    expect(screen.queryByRole('switch')).toBeNull();
    expect(screen.queryByRole('combobox', { name: 'Image detail' })).toBeNull();
  });

  it('caps the document token range at the model context and flags a value above it', async () => {
    render(
      <StatefulFields initial={embeddingDraft()} model={visionModel} onDraftChange={vi.fn()} />,
    );
    const documentTokens = fieldInput('Document tokens');
    expect(documentTokens.max).toBe('8192');
    expect(documentTokens.min).toBe('2048');

    fireEvent.change(documentTokens, { target: { value: '9000' } });

    expect((await screen.findByRole('alert')).textContent).toBe('Must be between 2048 and 8192.');
    expect(documentTokens.getAttribute('aria-invalid')).toBe('true');
  });

  it('shows an unsupported stored budget as such and reports it until another is chosen', () => {
    const onFieldValidity = vi.fn();
    const draft = { ...embeddingDraft(), images: { ...embeddingDraft().images, soft_token_budget: 300 } };
    const { rerender } = render(
      <EmbeddingImageFields draft={draft} model={visionModel} onChange={vi.fn()} onFieldValidity={onFieldValidity} />,
    );
    const select = screen.getByRole('combobox', { name: 'Image detail' }) as HTMLSelectElement;
    expect(select.value).toBe('300');
    expect(select.options[0].textContent).toBe('300 (not supported by this model)');
    expect(onFieldValidity).toHaveBeenLastCalledWith('soft_token_budget', 'Choose an image detail this model supports.');

    rerender(
      <EmbeddingImageFields draft={embeddingDraft()} model={visionModel} onChange={vi.fn()} onFieldValidity={onFieldValidity} />,
    );
    expect(onFieldValidity).toHaveBeenLastCalledWith('soft_token_budget', null);
  });

  it('re-judges a typed document budget when the model cap arrives', async () => {
    // Before models load the range is the backend-wide 32,768; once the model's 8,192 cap is
    // known, a value typed in between must turn invalid without being edited again.
    const { rerender } = render(
      <EmbeddingImageFields draft={embeddingDraft()} model={undefined} onChange={vi.fn()} onFieldValidity={vi.fn()} />,
    );
    fireEvent.change(fieldInput('Document tokens'), { target: { value: '9000' } });
    expect(screen.queryByRole('alert')).toBeNull();

    rerender(
      <EmbeddingImageFields draft={embeddingDraft()} model={visionModel} onChange={vi.fn()} onFieldValidity={vi.fn()} />,
    );
    expect((await screen.findByRole('alert')).textContent).toBe('Must be between 2048 and 8192.');
  });
});
