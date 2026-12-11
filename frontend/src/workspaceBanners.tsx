// Banners at the top of the workspace (and the app root) for problems no view reports itself.

import { useEffect, useState } from 'react';
import { api } from './lib/api';
import type { NoteLoadIssue } from './types';

export function NoteLoadIssuesBanner() {
  const [issues, setIssues] = useState<NoteLoadIssue[]>([]);
  const [dismissed, setDismissed] = useState(false);

  useEffect(() => {
    api.noteLoadIssues().then(setIssues).catch(console.error);
  }, []);

  if (dismissed || issues.length === 0) return null;

  return (
    <div className="note-load-issues-banner" role="alert">
      <div className="note-load-issues-banner-text">
        <strong>{issues.length}</strong> file{issues.length === 1 ? '' : 's'} in this book (notes,
        commentary, categories or worlds) could not be read and {issues.length === 1 ? 'was' : 'were'} left
        untouched on disk.
        {/* Collapsed and height-capped: a long list must not push the view off a phone screen. */}
        <details className="note-load-issues-banner-details">
          <summary>Show files</summary>
          <ul>
            {issues.map((issue) => (
              <li key={issue.path}>
                {issue.path} — {issue.error}
              </li>
            ))}
          </ul>
        </details>
      </div>
      <button type="button" className="btn btn--sm" onClick={() => setDismissed(true)}>Dismiss</button>
    </div>
  );
}

// Surfaces failures of fire-and-forget UI actions that have no view of their own to report in.
export function DismissibleErrorBanner({ message, onDismiss }: { message: string; onDismiss: () => void }) {
  return (
    <div className="note-load-issues-banner" role="alert">
      <div className="note-load-issues-banner-text">{message}</div>
      <button type="button" className="btn btn--sm" onClick={onDismiss}>Dismiss</button>
    </div>
  );
}
