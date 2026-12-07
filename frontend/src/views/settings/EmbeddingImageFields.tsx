// Embedding settings added with EmbeddingGemma 2: the full-note token budget and how Picture and
// Drawing notes' images are embedded. Rendered inside the Embedding model panel, which owns the
// draft and the Save button.

import type { EmbeddingConfig, ModelManifest } from '../../types';
import { Field, Toggle } from './SettingsFields';
import { SettingsNumberInput } from './SettingsNumberInput';
import { SETTING_NUMBER_RANGES } from './settingsNumberRanges';

/** Mirrors `DEFAULT_IMAGE_SOFT_TOKEN_BUDGET` in `crates/syllepsis-core/src/config/images.rs`. */
const DEFAULT_IMAGE_SOFT_TOKEN_BUDGET = 280;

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
  const budgets = model?.vision?.allowed_soft_token_budgets ?? [];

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
          step={1024}
          onChange={(tokens) => onChange({ ...draft, max_document_tokens: tokens })}
          onFieldValidity={onFieldValidity}
        />
      </Field>
      {model?.vision ? (
        <>
          <Field
            label="Embed images"
            hint="Picture and Drawing notes become searchable by what their image shows."
          >
            <Toggle checked={images.enabled} onChange={(enabled) => setImages({ enabled })} />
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
                  onChange={(event) => setImages({ soft_token_budget: Number(event.target.value) })}
                >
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
                  onChange={(megapixels) => setImages({ max_decoded_megapixels: megapixels })}
                  onFieldValidity={onFieldValidity}
                />
              </Field>
            </>
          )}
        </>
      ) : (
        model && <p className="sv-field-hint">This model embeds text only; images are not searched by content.</p>
      )}
    </>
  );
}
