// Duplicate Review's two halves: the pairs to review and the questions flagged about two notes.

import type { DuplicateReviewTab } from '../open-questions/duplicateReviewTab';

export function DuplicateReviewTabs({ tab, pairCount, unresolvedQuestionCount, onChoose }: {
  tab: DuplicateReviewTab;
  /** Null until the queue has loaded. */
  pairCount: number | null;
  unresolvedQuestionCount: number;
  onChoose: (tab: DuplicateReviewTab) => void;
}) {
  const options: { tab: DuplicateReviewTab; label: string; count: number | null }[] = [
    { tab: 'pairs', label: 'Pairs', count: pairCount },
    { tab: 'questions', label: 'Questions', count: unresolvedQuestionCount },
  ];
  return (
    <div className="segmented dr-tabs" role="group" aria-label="Show">
      {options.map((option) => (
        <button
          key={option.tab}
          type="button"
          className="segmented__item"
          aria-pressed={option.tab === tab}
          onClick={() => onChoose(option.tab)}
        >
          {option.label}
          {option.count !== null && option.count > 0 && <span className="dr-tab-count">{option.count}</span>}
        </button>
      ))}
    </div>
  );
}
