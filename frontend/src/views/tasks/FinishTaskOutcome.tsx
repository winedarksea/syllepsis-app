// What finishing a task with a follow-up changes. The live counts (FollowUpCountsLine) stand above
// the dialog's buttons, where a phone never scrolls them away; the rest, with any items left behind
// by name, closes the form. The chosen items are not listed again: the dialog's own list is where
// they are read and changed.

import { categoryNamesVisibleInLists } from '../../lib/categoryVisibility';
import { useStore } from '../../lib/store';
import { shownChecklistItemText } from './checklistItemText';
import { describeFollowUpOutcome } from './taskHandoff';

export function FollowUpCountsLine({ copiedCount, newCount, leftBehindCount }: {
  copiedCount: number;
  newCount: number;
  leftBehindCount: number;
}) {
  return (
    <p className="finish-task-dialog__counts" role="status">
      {copiedCount + newCount > 0
        ? `New task · ${describeFollowUpOutcome({ copied: copiedCount, added: newCount, leftBehind: leftBehindCount })}`
        : 'Choose an item or type new work to create a follow-up.'}
    </p>
  );
}

interface FinishTaskOutcomeProps {
  alreadyDone: boolean;
  /** Unchecked items that stay in the task only. */
  leftBehindItems: readonly string[];
  categories: readonly string[];
}

export function FinishTaskOutcome({ alreadyDone, leftBehindItems, categories }: FinishTaskOutcomeProps) {
  const declaredCategories = useStore((state) => state.categories);
  const shownCategories = categoryNamesVisibleInLists(categories, declaredCategories);
  const shownTags = shownCategories.map((category) => `#${category}`).join(' ');
  // Hidden ones are copied too but not named, as everywhere else.
  const categoriesText = shownCategories.length < categories.length
    ? `${shownTags ? `${shownTags} and ` : ''}this task’s hidden categories`
    : shownTags;
  return (
    <section className="finish-task-dialog__outcome" aria-label="What will change">
      <h3 className="finish-task-dialog__label">What will change</h3>
      <p>{alreadyDone ? 'This task stays Done. Its checklist is unchanged.' : 'This task is marked Done. Its checklist is unchanged.'}</p>
      {leftBehindItems.length > 0 && (
        <p className="finish-task-dialog__hint">
          Left behind: {leftBehindItems.map(shownChecklistItemText).join(' · ')}
        </p>
      )}
      <p className="finish-task-dialog__hint">
        The new task links back to this one{categoriesText ? ` and keeps ${categoriesText}` : ''}.
      </p>
    </section>
  );
}
