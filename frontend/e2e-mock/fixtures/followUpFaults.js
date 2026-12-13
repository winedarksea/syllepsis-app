// Fault names for finish_task_with_follow_up, armed by scenarios with state.failNextWrite(name).
// Kept free of imports so Node-side scenarios can load it (the handlers import TypeScript).
export const FOLLOW_UP_FAULTS = Object.freeze({
  /** Writing the follow-up fails: nothing changes. */
  createFollowUp: 'finish_task_with_follow_up:create',
  /** The follow-up is written, then closing the original fails. */
  closeOriginal: 'finish_task_with_follow_up:close-original',
});
