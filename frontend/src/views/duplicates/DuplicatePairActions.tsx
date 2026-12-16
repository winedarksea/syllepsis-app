// The pair's decision row: Merge, Link, Flag for review, Keep both and Skip. Where the two notes give
// different values, Flag for review and Link lead: merging would settle a question nobody answered.
// Flag for review saves a question and leaves the pair in the queue. "Keep both" is the core dismissal
// (app/duplicate_review/dismissals.rs): a synced file holding both notes' content fingerprints,
// so the pair stays out of the queue, on every device, until either note's title, summary or text
// changes (or either note is PIN-locked or purged). Skip writes nothing.

export const KEEP_BOTH_RULE = 'Keep both hides this pair until either note’s title, summary or text changes.';

export function DuplicatePairActions({
  busy, notesDisagree, mergeHint, linkHint, onMerge, onLink, onFlagForReview, onKeepBoth, onSkip,
}: {
  busy: boolean;
  /** The notes give different values for what is otherwise the same text. */
  notesDisagree: boolean;
  /** Tooltips naming the note each action writes into. */
  mergeHint: string;
  linkHint: string;
  onMerge: () => void;
  onLink: () => void;
  onFlagForReview: () => void;
  onKeepBoth: () => void;
  onSkip: () => void;
}) {
  const mergeButton = (
    <button
      key="merge"
      type="button"
      className={notesDisagree ? 'btn' : 'btn btn--primary'}
      disabled={busy}
      onClick={onMerge}
      title={`${mergeHint} (m)`}
    >
      Merge…
    </button>
  );
  const linkButton = (
    <button key="link" type="button" className="btn" disabled={busy} onClick={onLink} title={`${linkHint} (l)`}>
      Link
    </button>
  );
  const flagButton = (
    <button
      key="flag"
      type="button"
      className={notesDisagree ? 'btn btn--primary' : 'btn'}
      disabled={busy}
      onClick={onFlagForReview}
      title="Save a question about these two notes to settle later"
    >
      Flag for review…
    </button>
  );
  return (
    <div className="dr-actions-bar">
      <div className="dr-actions">
        {notesDisagree ? [flagButton, linkButton, mergeButton] : [mergeButton, linkButton, flagButton]}
        <button type="button" className="btn" disabled={busy} onClick={onKeepBoth} title={`${KEEP_BOTH_RULE} (d)`}>
          Keep both
        </button>
        <button
          type="button"
          className="btn btn--ghost"
          disabled={busy}
          onClick={onSkip}
          title="Move to the end of the queue for this session; nothing is saved (s)"
        >
          Skip
        </button>
      </div>
      <p className="dr-actions-rule">{KEEP_BOTH_RULE}</p>
    </div>
  );
}
