// What the task and its follow-up will say and hold, in the words both show afterwards.

import { categoryNamesVisibleInLists } from '../../lib/categoryVisibility';
import { FOLLOW_UP_LINK_BACK_PREFIX } from '../../lib/followUpBody';
import { useStore } from '../../lib/store';
import { shownChecklistItemText } from './checklistItemText';
import { describeContinuationCounts, describeHandoffCounts, type HandoffCounts } from './taskHandoff';

interface FollowUpPreviewProps {
  originalTitle: string;
  followUpTitle: string;
  counts: HandoffCounts;
  items: readonly string[];
  categories: readonly string[];
}

export function FollowUpPreview({ originalTitle, followUpTitle, counts, items, categories }: FollowUpPreviewProps) {
  const declaredCategories = useStore((state) => state.categories);
  const shownCategories = categoryNamesVisibleInLists(categories, declaredCategories);
  const someCategoriesHidden = shownCategories.length < categories.length;
  const shownTags = shownCategories.map((category) => `#${category}`).join(' ');
  // Hidden ones are copied too but not named, as everywhere else.
  const categoriesText = someCategoriesHidden
    ? `Categories: ${shownTags ? `${shownTags} and ` : ''}this task’s hidden categories`
    : shownTags ? `Categories: ${shownTags}` : 'No categories';
  return (
    <section className="finish-task-dialog__preview" aria-label="Follow-up preview">
      <h3 className="finish-task-dialog__label">Preview</h3>
      {items.length > 0 && (
        <p className="finish-task-dialog__preview-summary">
          <span>This task: Done · {describeHandoffCounts(counts)}</span>
          <span>Follow-up: {describeContinuationCounts({ copied_count: counts.carried_count, new_count: counts.new_count })}</span>
        </p>
      )}
      <p className="finish-task-dialog__preview-title">{followUpTitle.trim() || 'Untitled task'}</p>
      {items.length > 0 ? (
        <ul className="finish-task-dialog__preview-items">
          {items.map((item, index) => <li key={index}>{shownChecklistItemText(item)}</li>)}
        </ul>
      ) : (
        <p className="finish-task-dialog__hint">Choose an item or type new work to create a follow-up.</p>
      )}
      <p className="finish-task-dialog__hint">{categoriesText}</p>
      <p className="finish-task-dialog__hint">{FOLLOW_UP_LINK_BACK_PREFIX}“{originalTitle}” (link)</p>
    </section>
  );
}
