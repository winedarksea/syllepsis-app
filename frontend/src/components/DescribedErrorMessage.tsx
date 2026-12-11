// Inline error from lib/describeError: the short summary always visible, the raw backend text in a
// disclosure so it can be read or copied for a bug report without flooding the view.

import type { DescribedError } from '../lib/describeError';
import './DescribedErrorMessage.css';

interface DescribedErrorMessageProps {
  error: DescribedError;
  className?: string;
  /** Words before the summary, e.g. "Publish failed: ". */
  prefix?: string;
}

export function DescribedErrorMessage({ error, className, prefix }: DescribedErrorMessageProps) {
  return (
    <div className={['described-error', className].filter(Boolean).join(' ')} role="alert">
      <span className="described-error-summary">{prefix}{error.summary}</span>
      {error.detail && (
        // Clicks inside the disclosure must not reach a dismiss-on-click banner around it.
        <details className="described-error-detail" onClick={(event) => event.stopPropagation()}>
          <summary>Details</summary>
          <pre>{error.detail}</pre>
        </details>
      )}
    </div>
  );
}
