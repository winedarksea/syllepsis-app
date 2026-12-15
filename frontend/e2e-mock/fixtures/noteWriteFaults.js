// Fault names for plain note writes, armed by scenarios with state.failNextWrite(name). Kept free
// of imports so Node-side scenarios can load it.
export const NOTE_WRITE_FAULTS = Object.freeze({
  /** create_note fails before anything is written. */
  create: 'create_note',
  /** update_note fails: the stored note stays as it was. */
  update: 'update_note',
});
