// Which half of Duplicate Review is showing: the pairs core found, or the writer's open questions.
// Kept for the session so Back from a question's note returns to the questions.

import { create } from 'zustand';
import { useStore } from '../../lib/store';

export type DuplicateReviewTab = 'pairs' | 'questions';

export const useDuplicateReviewTabStore = create<{ tab: DuplicateReviewTab }>(() => ({ tab: 'pairs' }));

export function chooseDuplicateReviewTab(tab: DuplicateReviewTab): void {
  useDuplicateReviewTabStore.setState({ tab });
}

/** Go to the open questions from anywhere. */
export function showOpenQuestions(): void {
  chooseDuplicateReviewTab('questions');
  useStore.getState().setView('duplicate_review');
}
