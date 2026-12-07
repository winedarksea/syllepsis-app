// Embedding settings added with EmbeddingGemma 2: the full-note token budget and how Picture and
// Drawing notes' images are embedded. Rendered inside the Embedding model panel, which owns the
// draft and the Save button.

import { useEffect } from 'react';
import type { EmbeddingConfig, ImageEmbeddingConfig, ModelManifest } from '../../types';
import { Field, Toggle } from './SettingsFields';
import { SettingsNumberInput } from './SettingsNumberInput';
import { SETTING_NUMBER_RANGES } from './settingsNumberRanges';

/** Mirrors `DEFAULT_IMAGE_SOFT_TOKEN_BUDGET` in `crates/syllepsis-core/src/config/images.rs`. */
const DEFAULT_IMAGE_SOFT_TOKEN_BUDGET = 280;
/** Arrow-key step for the document token budget: one kilotoken. */
const DOCUMENT_TOKENS_STEP = 1024;

export function EmbeddingImageFields({ draft, model, onChange, onFieldValidity }: {
  draft: EmbeddingConfig;
  /** Manifest of the selected model; undefined while models load. */
  model: ModelManifest | undefined;
  onChange: (next: EmbeddingConfig) => void;
  onFieldValidity: (field: string, message: string | null) => void;
}) {
  const documentRange = SETTING_NUMBER_RANGES.embedding.max_document_tokens;
  const documentTokenRange = model
    ? { ...documentRange, maximum: Math.min(documentRange.maximum, model.max_context_tokens) }
    : documentRange;
  const images = draft.images;
  const setImages = (patch: Partial<EmbeddingConfig['images']>) =>
    onChange({ ...draft, images: { ...images, ...patch } });

  return (
    <>
      <Field
        label="Document tokens"
        hint="How much of a long note its full-note vector reads (beginning and end). Longer is slower: on CPU about 5 s per note at 2,048 and 50 s at 8,192."
      >
        <SettingsNumberInput
          field="max_document_tokens"
          range={documentTokenRange}
          value={draft.max_document_tokens}
          step={DOCUMENT_TOKENS_STEP}
          onChange={(tokens) => onChange({ ...draft, max_document_tokens: tokens })}
          onFieldValidity={onFieldValidity}
        />
      </Field>
      {model?.vision ? (
        <ImageFields
          images={images}
          budgets={model.vision.allowed_soft_token_budgets}
          onChange={setImages}
          onFieldValidity={onFieldValidity}
        />
      ) : (
        model && <p className="sv-field-hint">This model embeds text only; images are not searched by content.</p>
      )}
    </>
  );
}

function ImageFields({ images, budgets, onChange, onFieldValidity }: {
  images: ImageEmbeddingConfig;
  /** The model's `vision.allowed_soft_token_budgets`. */
  budgets: number[];
  onChange: (patch: Partial<ImageEmbeddingConfig>) => void;
  onFieldValidity: (field: string, message: string | null) => void;
}) {
  // A hand-edited config can hold a budget this model does not offer: show it as such (rather
  // than a select silently displaying another value) and block Save until one is chosen.
  const budgetIsSupported = budgets.includes(images.soft_token_budget);
  useEffect(() => {
    onFieldValidity(
      'soft_token_budget',
      budgetIsSupported || !images.enabled ? null : 'Choose an image detail this model supports.',
    );
    // Unmounted (a text-only model chosen): no image field can block Save.
    return () => onFieldValidity('soft_token_budget', null);
  }, [budgetIsSupported, images.enabled, onFieldValidity]);

  return (
    <>
      <Field
        label="Embed images"
        hint="Picture and Drawing notes become searchable by what their image shows."
      >
        <Toggle checked={images.enabled} onChange={(enabled) => onChange({ enabled })} />
      </Field>
      {images.enabled && (
        <>
          <Field
            label="Image detail"
            hint="Vision tokens per image. More detail is slower: on CPU about 7 s per image at 280 and 45 s at 1,120. Changing it re-embeds every image."
          >
            <select
              className="sv-select"
              aria-label="Image detail"
              value={images.soft_token_budget}
              onChange={(event) => onChange({ soft_token_budget: Number(event.target.value) })}
            >
              {!budgetIsSupported && (
                <option value={images.soft_token_budget} disabled>
                  {`${images.soft_token_budget} (not supported by this model)`}
                </option>
              )}
              {budgets.map((budget) => (
                <option key={budget} value={budget}>
                  {budget === DEFAULT_IMAGE_SOFT_TOKEN_BUDGET ? `${budget} (default)` : budget}
                </option>
              ))}
            </select>
          </Field>
          <Field
            label="Largest image (megapixels)"
            hint="Bigger images are skipped rather than decoded, to bound memory use."
          >
            <SettingsNumberInput
              field="max_decoded_megapixels"
              range={SETTING_NUMBER_RANGES.embeddingImages.max_decoded_megapixels}
              value={images.max_decoded_megapixels}
              onChange={(megapixels) => onChange({ max_decoded_megapixels: megapixels })}
              onFieldValidity={onFieldValidity}
            />
          </Field>
        </>
      )}
    </>
  );
}
