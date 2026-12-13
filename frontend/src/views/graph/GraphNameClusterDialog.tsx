// "Name this cluster": pick a category, preview which notes gain it, then add it to every member
// in one backend call and show what happened to each note. Only categories change: the notes keep
// their place in the book, which is why this uses bulk_add_note_category and never placement.
// Core refuses categories that would change a note's privacy; the picker offers only the others.

import { useEffect, useId, useMemo, useRef, useState, type FormEvent } from 'react';
import { Dialog } from '../../components/Dialog';
import { DescribedErrorMessage } from '../../components/DescribedErrorMessage';
import { registerAndroidBackDismissal } from '../../lib/androidBackDismissal';
import { describeError, type DescribedError } from '../../lib/describeError';
import { placementApi } from '../../lib/placementApi';
import type { CategoryListing, GraphAnalysisNode } from '../../types';
import type { BulkCategoryReport } from '../../types/placement';
import { categoriesNoteboxMayAssign, categoryNameProblem } from '../notebox/noteboxCategoryChoices';
import { graphNodeTitle } from './graphSelection';
import { clusterCategoryPreview, reportOutcomeText, type ClusterCategoryPreview } from './nameClusterPreview';

type NamingStep =
  | { kind: 'choose' }
  | { kind: 'preview'; preview: ClusterCategoryPreview; error: DescribedError | null }
  | { kind: 'saving'; preview: ClusterCategoryPreview }
  | { kind: 'report'; report: BulkCategoryReport };

interface GraphNameClusterDialogProps {
  clusterLabel: string;
  members: readonly GraphAnalysisNode[];
  categories: readonly CategoryListing[];
  onClose: () => void;
  /** Called once the backend answered, so the map and sidebar can refresh behind the report. */
  onCategoryAdded: (report: BulkCategoryReport) => void;
}

function notesPhrase(count: number): string {
  return count === 1 ? '1 note' : `${count} notes`;
}

export function GraphNameClusterDialog({
  clusterLabel, members, categories, onClose, onCategoryAdded,
}: GraphNameClusterDialogProps) {
  const [step, setStep] = useState<NamingStep>({ kind: 'choose' });
  const [typedName, setTypedName] = useState('');
  const [showProblem, setShowProblem] = useState(false);
  const fieldRef = useRef<HTMLInputElement>(null);
  const datalistId = useId();
  const problemId = useId();
  const offered = useMemo(() => categoriesNoteboxMayAssign(categories), [categories]);
  const titlesById = useMemo(() => new Map(members.map((member) => [member.id, graphNodeTitle(member)])), [members]);
  const saving = step.kind === 'saving';

  // Android Back closes the dialog except mid-save, when the answer is still on its way.
  useEffect(() => (saving ? undefined : registerAndroidBackDismissal(onClose)), [onClose, saving]);

  const categoryName = typedName.trim().replace(/^#/, '');
  const problem = categoryNameProblem(categoryName, categories);

  const showPreview = (event: FormEvent) => {
    event.preventDefault();
    if (problem) {
      setShowProblem(true);
      return;
    }
    setStep({ kind: 'preview', preview: clusterCategoryPreview(members, categoryName), error: null });
  };

  const addCategory = async (event: FormEvent) => {
    event.preventDefault();
    if (step.kind !== 'preview') return;
    const { preview } = step;
    setStep({ kind: 'saving', preview });
    try {
      // Every member is sent, including ones already tagged, so the report covers the whole cluster.
      const report = await placementApi.bulkAddNoteCategory(members.map((member) => member.id), preview.category);
      setStep({ kind: 'report', report });
      onCategoryAdded(report);
    } catch (error) {
      // A throw means core refused the category itself and wrote nothing.
      setStep({ kind: 'preview', preview, error: describeError(error) });
    }
  };

  if (step.kind === 'choose') {
    return (
      <Dialog
        open
        onClose={onClose}
        title={`Name this cluster · ${notesPhrase(members.length)}`}
        size="sm"
        className="gv-name-cluster"
        onSubmit={showPreview}
        initialFocusRef={fieldRef}
        closeOnBackdropClick={false}
        actions={<>
          <button type="button" className="btn btn--ghost" onClick={onClose}>Cancel</button>
          <button type="submit" className="btn btn--primary">Preview</button>
        </>}
      >
        <p className="gv-name-cluster-intro">
          {`Adds a category to every note in “${clusterLabel}”. Notes keep their place in the book.`}
        </p>
        <label className="gv-name-cluster-field">
          Category
          <input
            ref={fieldRef}
            type="text"
            value={typedName}
            list={datalistId}
            autoComplete="off"
            aria-invalid={showProblem && !!problem}
            aria-describedby={showProblem && problem ? problemId : undefined}
            onChange={(event) => setTypedName(event.target.value)}
          />
        </label>
        <datalist id={datalistId}>
          {offered.map((category) => <option key={category.name} value={category.name}>{category.long_name}</option>)}
        </datalist>
        {showProblem && problem && <p className="gv-name-cluster-problem" id={problemId} role="alert">{problem}</p>}
      </Dialog>
    );
  }

  if (step.kind === 'report') {
    const { report } = step;
    const taggedCount = report.notes.filter((entry) => entry.outcome.kind !== 'failed').length;
    return (
      <Dialog
        open
        onClose={onClose}
        title={`#${report.category}: ${taggedCount} of ${notesPhrase(report.notes.length)} tagged`}
        size="md"
        className="gv-name-cluster"
        actions={<button type="button" className="btn btn--primary" onClick={onClose}>Done</button>}
      >
        <ul className="gv-name-cluster-notes" aria-label="What happened to each note">
          {report.notes.map((entry) => (
            <li key={entry.note_id} className={entry.outcome.kind === 'failed' ? 'is-failed' : undefined}>
              <strong>{titlesById.get(entry.note_id) ?? entry.note_id}</strong>
              <span>{reportOutcomeText(entry.outcome)}</span>
            </li>
          ))}
        </ul>
        {report.warnings.length > 0 && (
          <ul className="gv-name-cluster-warnings" aria-label="Warnings">
            {report.warnings.map((warning) => <li key={warning}>{warning}</li>)}
          </ul>
        )}
      </Dialog>
    );
  }

  const { preview } = step;
  const error = step.kind === 'preview' ? step.error : null;
  const changingCount = preview.notesGainingCategory.length;
  return (
    <Dialog
      open
      onClose={onClose}
      title={`Add #${preview.category} to ${notesPhrase(changingCount)}?`}
      size="md"
      className="gv-name-cluster"
      onSubmit={addCategory}
      dismissible={!saving}
      closeOnBackdropClick={false}
      actions={<>
        <button type="button" className="btn btn--ghost" disabled={saving} onClick={() => setStep({ kind: 'choose' })}>Back</button>
        <button type="submit" className="btn btn--primary" disabled={saving || changingCount === 0}>
          {saving ? 'Adding…' : `Add #${preview.category}`}
        </button>
      </>}
    >
      <p className="gv-name-cluster-intro">Only categories change. Every note stays where it is in the book.</p>
      {changingCount === 0 && <p className="gv-name-cluster-intro">Every note here already has #{preview.category}.</p>}
      <ul className="gv-name-cluster-notes" aria-label="Notes in this cluster">
        {preview.rows.map((row) => (
          <li key={row.noteId}>
            <strong>{titlesById.get(row.noteId) ?? row.noteId}</strong>
            <span>{row.alreadyTagged ? `Already has #${preview.category}` : `Gains #${preview.category}`}</span>
          </li>
        ))}
      </ul>
      {error && <DescribedErrorMessage error={error} prefix="Nothing was changed: " />}
    </Dialog>
  );
}
