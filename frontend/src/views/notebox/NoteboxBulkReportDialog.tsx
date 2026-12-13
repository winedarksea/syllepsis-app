// What a multi-select action could not do, note by note. Shown whenever any selected note was
// skipped or failed, so a partial result is never mistaken for a full one; those notes stay
// selected for a retry.

import { Dialog } from '../../components/Dialog';
import { bulkReportFailures, type NoteboxBulkReport } from './noteboxBulkActions';
import './NoteboxSelection.css';

interface NoteboxBulkReportDialogProps {
  report: NoteboxBulkReport;
  onDismiss: () => void;
}

export function NoteboxBulkReportDialog({ report, onDismiss }: NoteboxBulkReportDialogProps) {
  const failures = bulkReportFailures(report);
  const completedCount = report.entries.filter((entry) => entry.outcome === 'done' || entry.outcome === 'unchanged').length;
  return (
    <Dialog
      open
      onClose={onDismiss}
      title={`${report.actionLabel}: ${completedCount} of ${report.entries.length} done`}
      size="md"
      actions={<button type="button" className="btn btn--primary" onClick={onDismiss}>OK</button>}
    >
      <p>These notes were not changed. They stay selected so you can try again.</p>
      <ul className="notebox-bulk-report" aria-label="Notes not changed">
        {failures.map((entry) => (
          <li key={entry.noteId}>
            <strong>{entry.title}</strong>
            <span>{entry.outcome === 'skipped' ? 'Skipped' : 'Failed'}{entry.reason ? `: ${entry.reason}` : ''}</span>
          </li>
        ))}
      </ul>
      {report.warnings.length > 0 && (
        <ul className="notebox-bulk-report notebox-bulk-report--warnings" aria-label="Warnings">
          {report.warnings.map((warning) => <li key={warning}>{warning}</li>)}
        </ul>
      )}
    </Dialog>
  );
}
