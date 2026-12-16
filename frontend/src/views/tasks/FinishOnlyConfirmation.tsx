// "Finish only…": the second step of FinishTaskDialog, naming what would stay unchecked before the
// task is closed without a follow-up.

import { shownChecklistItemText } from './checklistItemText';

export function FinishOnlyConfirmation({ openItems }: { openItems: readonly string[] }) {
  if (openItems.length === 0) {
    return <p className="finish-task-dialog__lead">The task is marked Done and nothing else is created.</p>;
  }
  return (
    <>
      <p className="finish-task-dialog__lead">
        {openItems.length === 1 ? 'This item stays' : `These ${openItems.length} items stay`} unchecked in the finished
        task, and no new task is created:
      </p>
      <ul className="finish-task-dialog__left-behind">
        {openItems.map((item, index) => <li key={index}>{shownChecklistItemText(item)}</li>)}
      </ul>
    </>
  );
}
