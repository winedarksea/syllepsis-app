import { modelUnavailableReason } from './modelAvailability';
import type { LlmRouteStatus, LocalModelAvailability, ModelRef } from '../types';

export const LOCAL_PROVIDER = 'local';
export const PICK_CLOUD_PROVIDER_HINT = 'Choose a configured cloud provider under Provider override.';

interface LlmRouteFeedback {
  message: string;
  warning: boolean;
  blocksQueue: boolean;
}

function unavailable(message: string): LlmRouteFeedback {
  return { message, warning: true, blocksQueue: true };
}

export function llmRouteSummary(
  route: LlmRouteStatus | null,
  availability: LocalModelAvailability | null,
  override: ModelRef | null = null,
): LlmRouteFeedback {
  if (!route) {
    return unavailable('No AI configuration was found for this tool. Check Settings › AI & Language Models.');
  }
  if (route.execution_mode === 'disabled') {
    return unavailable('AI features are off for this book. Turn them on in Settings › AI & Language Models.');
  }

  const selection = override ?? route;
  const providerMatchesDefault = selection.provider === route.provider;
  if (selection.provider === LOCAL_PROVIDER) {
    const reason = modelUnavailableReason(availability, selection.model);
    if (reason) return unavailable(`Local model: ${reason}. ${PICK_CLOUD_PROVIDER_HINT}`);
    if (providerMatchesDefault && selection.model === route.model && !route.available) {
      return unavailable(`Local model not downloaded yet (Statistics › Local AI). ${PICK_CLOUD_PROVIDER_HINT}`);
    }
  } else if (providerMatchesDefault && !route.available) {
    const setup = 'Configure a cloud provider in Settings › AI & Language Models.';
    return unavailable(route.execution_mode === 'cloud'
      ? `The selected cloud provider needs setup. ${setup} You can also choose another provider below.`
      : `No AI provider is configured for this tool. ${setup} ${PICK_CLOUD_PROVIDER_HINT}`);
  }

  if (override && !override.model.trim()) {
    return { message: 'Choose a model for this run.', warning: false, blocksQueue: true };
  }
  const message = override
    ? 'Using the selected provider and model for this run.'
    : `${route.execution_mode === 'local' ? 'Local model' : 'Cloud provider'} ready.`;
  return { message, warning: false, blocksQueue: false };
}
