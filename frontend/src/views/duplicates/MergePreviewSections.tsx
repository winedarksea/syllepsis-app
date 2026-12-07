// Read-only parts of the merge preview: what the merge does besides writing the edited text.
// Each is shown before commit so nothing (inherited privacy, trashed notes, moved notes) happens
// unseen.

import type { MergeDraft, PriorRef, SuccessorRepoint } from '../../types';
import { MERGE_EDITABLE_FIELDS, type MergeConflictNotice, type MergeEditableField } from './mergeDraftReconcile';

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

/** A private successor's title is withheld by core: never look it up locally either. */
function withheldRepointLabel(repoint: SuccessorRepoint): string {
  return repoint.hidden_by_categories.length > 0
    ? `A note hidden by category ${repoint.hidden_by_categories.join(', ')}`
    : 'A hidden note';
}

export function MergeRepointsSection({ draft, noteLabel }: { draft: MergeDraft; noteLabel: NoteLabelLookup }) {
  if (draft.successor_repoints.length === 0) return null;
  return (
    <section className="merge-preview-section" aria-label="Notes that move">
      <h4>Notes that move</h4>
      <ul role="list">
        {draft.successor_repoints.map((repoint) => (
          <li key={repoint.note_id}>
            {repoint.title_withheld
              ? withheldRepointLabel(repoint)
              : `“${repoint.note_title || noteLabel(repoint.note_id)}”`}
            {' '}follows “{noteLabel(repoint.source_note_id)}”
            {' '}today and will sit {priorLabel(repoint.new_prior, noteLabel)}.
          </li>
        ))}
      </ul>
    </section>
  );
}

const FRESH_PROPOSAL_LABEL: Record<MergeEditableField, string> = {
  title: 'New proposed title',
  summary: 'New proposed summary',
  body: 'New proposed body',
};

/** Changed participants, and for each field where the user's edit was kept although the proposal
 * changed underneath it, the fresh proposal read-only with a "Keep mine" the user must press
 * before committing again (until then the commit could overwrite the change unseen). */
export function MergeConflictSection({
  notice,
  noteLabel,
  unconfirmedFields,
  onKeepMine,
}: {
  notice: MergeConflictNotice;
  noteLabel: NoteLabelLookup;
  unconfirmedFields: MergeEditableField[];
  onKeepMine: (field: MergeEditableField) => void;
}) {
  const changedLabels = notice.changedNoteIds.map(noteLabel);
  const fieldsWithFreshValue = MERGE_EDITABLE_FIELDS.filter((field) => notice.freshValuesBesideEdits[field] !== undefined);
  return (
    <section className="merge-preview-section merge-preview-conflict" role="status" aria-label="Merge conflict">
      <h4>Notes changed since this preview</h4>
      <p>
        {changedLabels.length > 0 ? `Changed: ${changedLabels.join(', ')}. ` : ''}
        The preview was refreshed and your edited text was kept. Review it, then commit again.
      </p>
      {fieldsWithFreshValue.map((field) => (
        <div key={field} className="merge-preview-field">
          <label className="merge-preview-field">
            {FRESH_PROPOSAL_LABEL[field]} (copy anything you want into your edit)
            <textarea readOnly value={notice.freshValuesBesideEdits[field]} rows={field === 'body' ? 6 : 2} />
          </label>
          {unconfirmedFields.includes(field) ? (
            <button type="button" className="picker-btn picker-btn-secondary" onClick={() => onKeepMine(field)}>
              Keep my {field}
            </button>
          ) : (
            <span className="merge-preview-muted">Keeping your {field}.</span>
          )}
        </div>
      ))}
    </section>
  );
}
