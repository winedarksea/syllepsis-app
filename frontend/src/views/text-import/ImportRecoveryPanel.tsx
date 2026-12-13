import type { ImportRecoveryState } from './commitOutcome';
import './ImportRecoveryPanel.css';

function noteCountText(count: number): string {
  return `${count} note${count === 1 ? '' : 's'}`;
}

interface ImportRecoveryPanelProps {
  recovery: ImportRecoveryState;
  /** Notes a retry would send: exactly the unsaved remainder now in the preview. */
  retryCount: number;
  retryDisabled: boolean;
  /** True when the panel owns the page's one primary button (see importPrimaryAction). */
  ownsPrimaryAction: boolean;
  onRetry: () => void;
  /** Opens Notebox ▸ This import on the import the notes were saved under. */
  onReviewImportedNotes: (importBatchId: string) => void;
}

/**
 * What the last Import did. Import stays on screen after every outcome, so this is where the
 * user sees which notes are saved, which still need a retry, and how to look at what landed.
 */
export function ImportRecoveryPanel({
  recovery, retryCount, retryDisabled, ownsPrimaryAction, onRetry, onReviewImportedNotes,
}: ImportRecoveryPanelProps) {
  const actionClass = (primary: boolean) => (primary && ownsPrimaryAction ? 'btn btn--primary' : 'btn');
  const reviewButton = (importBatchId: string | null, primary: boolean) => importBatchId && (
    <button
      type="button"
      className={actionClass(primary)}
      onClick={() => onReviewImportedNotes(importBatchId)}
    >
      Review imported notes
    </button>
  );
  const retryButton = retryCount > 0 && (
    <button type="button" className={actionClass(true)} disabled={retryDisabled} onClick={onRetry}>
      Retry {noteCountText(retryCount)}
    </button>
  );

  if (recovery.kind === 'imported') {
    return (
      <section className="ti-recovery ti-recovery--done" role="status" aria-label="Import result">
        <p className="ti-recovery-message">Imported {noteCountText(recovery.importedCount)}.</p>
        <div className="ti-recovery-actions">{reviewButton(recovery.importBatchId, true)}</div>
      </section>
    );
  }

  if (recovery.kind === 'not_saved') {
    return (
      <section className="ti-recovery ti-recovery--failed" role="alert" aria-label="Import result">
        <p className="ti-recovery-message">Nothing was saved: {recovery.message.replace(/\.$/, '')}. The preview is unchanged.</p>
        <div className="ti-recovery-actions">{retryButton}</div>
      </section>
    );
  }

  if (recovery.kind === 'unmatched') {
    return (
      <section className="ti-recovery ti-recovery--failed" role="alert" aria-label="Import result">
        <p className="ti-recovery-message">{recovery.message}</p>
        <div className="ti-recovery-actions">{reviewButton(recovery.importBatchId, false)}</div>
      </section>
    );
  }

  return (
    <section className="ti-recovery ti-recovery--failed" role="alert" aria-label="Import result">
      <p className="ti-recovery-message">{recovery.message}</p>
      <dl className="ti-recovery-counts">
        <div><dt>Saved · removed from the preview</dt><dd>{recovery.savedCount}</dd></div>
        <div><dt>Needs retry</dt><dd>{recovery.needsRetryCount}</dd></div>
        <div><dt>Waiting</dt><dd>{recovery.waitingCount}</dd></div>
      </dl>
      <div className="ti-recovery-actions">
        {reviewButton(recovery.importBatchId, false)}
        {retryButton}
      </div>
    </section>
  );
}

/** Shown while the source text or split options differ from what produced the preview. */
export function StalePreviewNotice({ busy, ownsPrimaryAction, onRefresh, onKeep }: {
  busy: boolean;
  ownsPrimaryAction: boolean;
  onRefresh: () => void;
  onKeep: () => void;
}) {
  return (
    <div className="ti-recovery ti-recovery--stale" role="status">
      <p className="ti-recovery-message">
        The source or split settings changed since this preview. Import is paused until you choose.
      </p>
      <div className="ti-recovery-actions">
        <button type="button" className={ownsPrimaryAction ? 'btn btn--primary' : 'btn'} disabled={busy} onClick={onRefresh}>Refresh preview</button>
        <button type="button" className="btn" disabled={busy} onClick={onKeep}>Keep edited preview</button>
      </div>
    </div>
  );
}
