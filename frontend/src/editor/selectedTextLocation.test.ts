import { describe, expect, it } from 'vitest';
import { locateSelectedTextInBody } from './selectedTextLocation';

const sliceOf = (body: string, selected: string) =>
  locateSelectedTextInBody(body, selected).map((range) => body.slice(range.start, range.end));

describe('locateSelectedTextInBody', () => {
  it('finds a selection inside one paragraph exactly', () => {
    expect(sliceOf('Intro.\n\nThe mounting angle was 30°.', 'mounting angle')).toEqual(['mounting angle']);
  });

  it('accepts rendered paragraph breaks and hidden heading markers between paragraphs', () => {
    const body = 'Intro.\n\n## Trial 14\n\nAngle 30°.\n\n## Trial 15';
    // Rendered text drops "## " and may join blocks with one line break.
    expect(sliceOf(body, 'Trial 14\nAngle 30°.')).toEqual(['## Trial 14\n\nAngle 30°.']);
  });

  it('takes a list item’s marker along when the selection runs to the end of its line', () => {
    expect(sliceOf('- first\n- second\n', 'second')).toEqual(['- second']);
  });

  it('leaves a heading marker alone when only part of the heading is selected', () => {
    expect(sliceOf('## Trial 14\n', 'Trial')).toEqual(['Trial']);
  });

  it('reports every occurrence so the caller can ask which one', () => {
    expect(locateSelectedTextInBody('angle here, angle there', 'angle')).toHaveLength(2);
  });

  it('finds nothing when formatting sits inside the selection or the selection is blank', () => {
    expect(locateSelectedTextInBody('a **bold** word', 'a bold word')).toEqual([]);
    expect(locateSelectedTextInBody('text', '  \n')).toEqual([]);
  });

  it('treats regular-expression characters literally', () => {
    expect(sliceOf('cost (approx.) $5 [est]', '(approx.) $5 [est]')).toEqual(['(approx.) $5 [est]']);
  });
});
