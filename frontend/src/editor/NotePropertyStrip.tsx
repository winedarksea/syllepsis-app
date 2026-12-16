// The everyday fields of a note: workflow status (menu), due date, classification, place in the
// book and checklist progress. On wide screens a line under the title ('strip'); on phones the top
// of Details as labelled rows ('rows'). Details keeps the rare fields below them.
// Field edits go through `onChange` into the editor's draft and save with it, exactly like
// Details (so a status picked here and one picked there follow the same date rules); the book
// position changes only through the Place in book dialog. Done with unchecked items goes through
// the shared finish flow: "Finish and create follow-up" writes on the backend (after saving the
// draft), then the draft adopts Done by the same date rules so the next save agrees with it, plus
// the handoff record, which the lines under the fields show.

import type { ReactNode } from 'react';
import { Icon } from '../components/Icon';
import { OverflowMenu, type OverflowMenuAnyEntry } from '../components/OverflowMenu';
import { useStore } from '../lib/store';
import { noteIsTask, noteWithWorkflowStatus } from '../lib/taskStatusDates';
import { humanize } from '../lib/utils';
import type { PlacementEditorSession, PlacementSequenceControl } from '../placement';
import { followUpChoiceLabel } from '../views/tasks/taskHandoff';
import { TaskHandoffLines } from '../views/tasks/TaskHandoffLines';
import { taskDisplayTitle } from '../views/tasks/taskModel';
import { useFinishTaskFlow, type FinishTaskSubject } from '../views/tasks/useFinishTaskFlow';
import { NOTEBOX_CLASSIFICATIONS } from '../views/noteboxOptions';
import { CLASSIFICATION_KINDS, NOTE_STATUSES, localDateString } from './metaPanelOptions';
import { followUpWriteInEditorSession } from './followUpWriteInEditorSession';
import { NotePositionControl } from './NotePositionControl';
import { NO_STATUS_LABEL, describeChecklistProgress, notePropertyStripFields } from './notePropertyStripModel';
import type { Category, ClassificationKind, NoteDto, NoteStatus } from '../types';
import './NotePropertyStrip.css';

const STRIP_ICON_SIZE = 16;

export interface NotePropertyStripProps {
  note: NoteDto;
  categories: Category[];
  onChange: (next: NoteDto) => void;
  placementEditorSession: PlacementEditorSession;
  placementSequence?: PlacementSequenceControl;
  /** The title as typed in the editor, for the Place in book dialog heading. */
  liveTitle: string;
  /** The live body for checklist progress; null when it cannot be read (PIN-locked). */
  bodyMarkdown: string | null;
  /** 'strip': one wrapping line of quiet controls. 'rows': one labelled row per field (phone
   *  Details), with the full "Place in book…" label. */
  layout?: 'strip' | 'rows';
}

export function NotePropertyStrip({
  note, categories, onChange, placementEditorSession,
  placementSequence, liveTitle, bodyMarkdown, layout = 'strip',
}: NotePropertyStripProps) {
  const fields = notePropertyStripFields(note, bodyMarkdown);
  const asRows = layout === 'rows';
  // Rows name each field beside its control; the strip relies on the controls' own labels.
  const field = (label: string, control: ReactNode) => (asRows
    ? <div className="note-property-strip__row"><span className="note-property-strip__row-label">{label}</span>{control}</div>
    : control);

  const currentStatus = note.metadata.status ?? undefined;
  const openEditor = useStore((state) => state.openEditor);
  const taskTitle = taskDisplayTitle({ title: liveTitle });
  const { requestStatusChange, requestFinishWithFollowUp, finishTaskDialog } = useFinishTaskFlow({
    applyStatus: (_noteId, status) => onChange(noteWithWorkflowStatus(note, status ?? undefined, localDateString())),
    runFollowUpWrite: (write) => followUpWriteInEditorSession(placementEditorSession, note.id, write),
    onFinishedWithFollowUp: (outcome) => {
      const doneNote = noteWithWorkflowStatus(note, 'done', localDateString());
      onChange({ ...doneNote, metadata: { ...doneNote.metadata, handoff: outcome.original.metadata.handoff } });
    },
  });
  const finishSubject: FinishTaskSubject = {
    noteId: note.id,
    title: taskTitle,
    categories: note.categories,
    alreadyDone: currentStatus === 'done',
    // A locked note's items cannot be copied in plaintext, so Done stays a plain change.
    bodyMarkdown: note.pin_locked ? null : bodyMarkdown,
  };
  const chooseStatus = (status: NoteStatus | undefined) => {
    if (status === currentStatus) return;
    void requestStatusChange(finishSubject, status ?? null);
  };
  // A locked note has no readable items to copy and no record to show.
  const handoff = note.pin_locked ? undefined : note.metadata.handoff;
  const latestHandoff = handoff?.handed_off_to?.at(-1);
  const followUpLabel = noteIsTask(note) && !note.pin_locked ? followUpChoiceLabel(currentStatus, latestHandoff) : null;
  const statusItems: OverflowMenuAnyEntry[] = [
    { type: 'radio', key: 'none', label: NO_STATUS_LABEL, checked: !currentStatus, onSelect: () => chooseStatus(undefined) },
    ...NOTE_STATUSES.map((status): OverflowMenuAnyEntry => ({
      type: 'radio', key: status, label: humanize(status), checked: currentStatus === status,
      onSelect: () => chooseStatus(status),
    })),
    ...(followUpLabel
      ? [
        { type: 'separator', key: 'before-follow-up' } as const,
        { key: 'follow-up', label: followUpLabel, onSelect: () => { void requestFinishWithFollowUp(finishSubject); } },
      ]
      : []),
  ];

  const setDueDate = (value: string) => onChange({
    ...note,
    metadata: { ...note.metadata, dates: { ...note.metadata.dates, due: value ? { date: value } : undefined } },
  });
  const setClassification = (kind: ClassificationKind) => onChange({
    ...note,
    metadata: { ...note.metadata, classification: { ...note.metadata.classification, kind } },
  });

  return (
    <div
      className={`note-property-strip note-property-strip--${layout}`}
      role="group"
      aria-label="Note properties"
    >
      {field('Status', (
        <OverflowMenu
          items={statusItems}
          align="start"
          triggerAriaLabel={`Status: ${fields.statusLabel}`}
          triggerClassName="btn btn--ghost btn--sm note-property-strip__status"
          triggerContent={(
            <>
              <span className="note-property-strip__status-label" data-status={currentStatus ?? 'none'}>
                {fields.statusLabel}
              </span>
              <Icon name="expand_more" size={STRIP_ICON_SIZE} />
            </>
          )}
          menuAriaLabel="Workflow status"
        />
      ))}

      {fields.showDueDate && (
        <label className="note-property-strip__field">
          <span className="note-property-strip__field-label">Due</span>
          <input
            type="date"
            className="note-property-strip__date"
            data-empty={fields.dueDateValue === ''}
            value={fields.dueDateValue}
            onChange={(event) => setDueDate(event.target.value)}
          />
        </label>
      )}

      {field('Classification', (
        <select
          className="note-property-strip__select"
          aria-label="Classification"
          value={note.metadata.classification.kind}
          onChange={(event) => setClassification(event.target.value as ClassificationKind)}
        >
          {CLASSIFICATION_KINDS.map((kind) => <option key={kind} value={kind}>{NOTEBOX_CLASSIFICATIONS[kind]}</option>)}
        </select>
      ))}

      {field('Book position', (
        <NotePositionControl
          note={note}
          categories={categories}
          editorSession={placementEditorSession}
          placementSequence={placementSequence}
          liveTitle={liveTitle}
          fullPlaceLabel={asRows}
        />
      ))}

      {fields.progress && field('Checklist', (
        <span
          className="note-property-strip__progress"
          role="img"
          aria-label={describeChecklistProgress(fields.progress)}
          title={describeChecklistProgress(fields.progress)}
        >
          {asRows
            ? `${fields.progress.done} of ${fields.progress.total} done`
            : <><Icon name="checklist" size={STRIP_ICON_SIZE} />{fields.progress.done}/{fields.progress.total}</>}
        </span>
      ))}
      <TaskHandoffLines
        taskTitle={taskTitle}
        status={currentStatus}
        handoff={latestHandoff}
        continues={handoff?.continues}
        onOpenNote={openEditor}
      />
      {finishTaskDialog}
    </div>
  );
}
