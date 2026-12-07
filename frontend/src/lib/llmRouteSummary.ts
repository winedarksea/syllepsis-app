// The one-line route status under the AI tool picker. A route that is not ready says why and what
// to do, instead of "local route · not ready" beside a disabled button.

import { modelUnavailableReason } from './modelAvailability';
import type { LlmRouteStatus, LocalModelAvailability } from '../types';

export const PICK_CLOUD_PROVIDER_HINT = 'Pick a cloud provider under Provider override to run this tool.';

export function llmRouteSummary(
  route: LlmRouteStatus | null | undefined,
  availability: LocalModelAvailability | null,
): string {
  if (!route) return 'Route unavailable';
  if (route.available) return `${route.execution_mode} route · available`;
  if (route.execution_mode === 'local') {
    const reason = modelUnavailableReason(availability, route.model);
    if (reason) return `Local model: ${reason}. ${PICK_CLOUD_PROVIDER_HINT}`;
    return `Local model not downloaded yet (Statistics › Local AI). ${PICK_CLOUD_PROVIDER_HINT}`;
  }
  return `${route.execution_mode} route · not ready`;
}
