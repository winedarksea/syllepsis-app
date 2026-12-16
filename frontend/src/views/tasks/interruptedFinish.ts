// An interrupted "Finish and create follow-up" as the saved follow-up itself records it: it names the
// task it continues, and the task does not name it. Found even after an app restart, when the
// attempt in memory (finishTaskAttempts.ts) is gone.

import { api } from '../../lib/api';
import { localDateString } from '../../lib/localDate';
import { ulidTail } from '../../lib/noteLinks';
import type { FinishTaskWithFollowUpRequest } from '../../types';
import type { AttemptedFollowUp } from './finishTaskAttempts';

export interface InterruptedFinish {
  request: FinishTaskWithFollowUpRequest;
  followUp: Extract<AttemptedFollowUp, { state: 'saved' }>;
}

export async function findInterruptedFinish(taskId: string): Promise<InterruptedFinish | null> {
  let saved;
  try {
    saved = await api.findUnfinishedFollowUp(taskId);
  } catch (error) {
    // Rare to have one at all, so a failed look must not keep the writer from finishing the task.
    console.warn('Finish with follow-up: could not look for an interrupted one', error);
    return null;
  }
  if (!saved) return null;
  return {
    followUp: { state: 'saved', noteId: saved.follow_up_id, pinLocked: saved.pin_locked },
    request: {
      original_id: taskId,
      follow_up_ulid: ulidTail(saved.follow_up_id),
      follow_up_title: saved.title,
      carried_items: saved.carried_items,
      new_items: saved.new_items,
      categories: saved.categories,
      today_date: localDateString(),
      // It may have been edited since, so its items are shown, not checked against the record.
      links_saved_follow_up_only: true,
    },
  };
}
