// Debounced, latest-wins preview requests for the dialog (placement and removal previews alike).
// Only read-only preview commands go through here; a reply for arguments the writer has since
// changed is dropped, so the strip never shows a preview for a choice no longer on screen.

import { useEffect, useRef, useState } from 'react';
import { describeError } from '../lib/describeError';
import { PLACEMENT_DIALOG_CONFIG } from './placementDialogConfig';

export type PreviewRequestState<Preview> =
  | { status: 'idle' }
  | { status: 'loading' }
  | { status: 'ready'; preview: Preview }
  | { status: 'failed'; message: string };

/** `requestKey` identifies the arguments (null = nothing to preview yet); `fetchPreview` is called
 * with the arguments current when the debounce fires. */
export function useDebouncedLatestPreview<Preview>(
  requestKey: string | null,
  fetchPreview: () => Promise<Preview>,
): PreviewRequestState<Preview> {
  const [state, setState] = useState<PreviewRequestState<Preview>>({ status: 'idle' });
  const fetchPreviewRef = useRef(fetchPreview);
  fetchPreviewRef.current = fetchPreview;
  const latestRequestSerialRef = useRef(0);

  useEffect(() => {
    const requestSerial = ++latestRequestSerialRef.current;
    if (requestKey === null) {
      setState({ status: 'idle' });
      return;
    }
    setState({ status: 'loading' });
    const timer = window.setTimeout(() => {
      fetchPreviewRef.current().then(
        (preview) => {
          if (requestSerial === latestRequestSerialRef.current) setState({ status: 'ready', preview });
        },
        (error: unknown) => {
          if (requestSerial === latestRequestSerialRef.current) {
            setState({ status: 'failed', message: describeError(error).summary });
          }
        },
      );
    }, PLACEMENT_DIALOG_CONFIG.previewDebounceMilliseconds);
    return () => window.clearTimeout(timer);
  }, [requestKey]);

  return state;
}
