// Read-only parts of the merge preview: what the merge does besides writing the edited text.
// Each is shown before commit so nothing (inherited privacy, trashed notes, moved notes) happens
// unseen.

import type { MergeDraft, PriorRef } from '../../types';
import type { MergeConflictNotice } from './mergeDraftReconcile';

type NoteLabelLookup = (noteId: string) => string;

export function MergePrivacySection({ draft }: { draft: MergeDraft }) {
  const { warnings } = draft.privacy;
  return (
    <section className="merge-preview-section" aria-label="Privacy after merge">
      <h4>Privacy</h4>
      {warnings.length === 0 ? (
        <p className="merge-preview-muted">The merged note gains no new privacy restrictions.</p>
      ) : (
        <ul className="merge-preview-warnings" role="list">
          {warnings.map((warning) => (
            <li key={`${warning.source_note_id}:${warning.protection}:${warning.via_category ?? ''}`}>
              {warning.message}
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

export function MergeTrashedSourcesSection({ draft, noteLabel }: { draft: MergeDraft; noteLabel: NoteLabelLookup }) {
  return (
    <section className="merge-preview-section" aria-label="Notes moved to the trash">
      <h4>Moved to the trash (restorable)</h4>
      <ul role="list">
        {draft.source_note_ids.map((noteId) => <li key={noteId}>{noteLabel(noteId)}</li>)}
      </ul>
      <p className="merge-preview-muted">Links to these notes will open the merged note.</p>
    </section>
  );
}

function priorLabel(prior: PriorRef, noteLabel: NoteLabelLookup): string {
  return 'note' in prior ? `after “${noteLabel(prior.note)}”` : `at the start of “${prior.category}”`;
}

export function MergeRepointsSection({ draft, noteLabel }: { draft: MergeDraft; noteLabel: NoteLabelLookup }) {
  if (draft.successor_repoints.length === 0) return null;
  return (
    <section className="merge-preview-section" aria-label="Notes that move">
      <h4>Notes that move</h4>
      <ul role="list">
        {draft.successor_repoints.map((repoint) => (
          <li key={repoint.note_id}>
            “{repoint.note_title || noteLabel(repoint.note_id)}” follows “{noteLabel(repoint.source_note_id)}”
            {' '}today and will sit {priorLabel(repoint.new_prior, noteLabel)}.
          </li>
        ))}
      </ul>
    </section>
  );
}

export function MergeConflictSection({ notice, noteLabel }: { notice: MergeConflictNotice; noteLabel: NoteLabelLookup }) {
  const changedLabels = notice.changedNoteIds.map(noteLabel);
  return (
    <section className="merge-preview-section merge-preview-conflict" role="status" aria-label="Merge conflict">
      <h4>Notes changed since this preview</h4>
      <p>
        {changedLabels.length > 0 ? `Changed: ${changedLabels.join(', ')}. ` : ''}
        The preview was refreshed and your edited text was kept. Review it, then commit again.
      </p>
      {notice.newProposedBodyBesideEdit !== null && (
        <label className="merge-preview-field">
          New proposed body (copy anything you want into your edit)
          <textarea readOnly value={notice.newProposedBodyBesideEdit} rows={6} />
        </label>
      )}
    </section>
  );
}
