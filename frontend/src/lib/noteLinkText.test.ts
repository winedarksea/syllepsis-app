import { describe, expect, it } from 'vitest';
import { LOCKED_NOTE_LINK_TEXT, noteLinkText } from './noteLinkText';

describe('noteLinkText', () => {
  it('uses the title, else the first body line, else the summary', () => {
    expect(noteLinkText({ title: 'Response method', firstLine: 'x', summary: 'y' })).toBe('Response method');
    expect(noteLinkText({ title: '', firstLine: '- pump check', summary: 'Pump calibration notes' })).toBe('pump check');
    expect(noteLinkText({ title: '', firstLine: '', summary: 'Pump calibration notes' })).toBe('Pump calibration notes');
  });

  it('never carries a PIN-locked note\'s title', () => {
    expect(noteLinkText({ title: 'Q3 layoff plan', firstLine: '', summary: '', pinLocked: true })).toBe(LOCKED_NOTE_LINK_TEXT);
  });
});
