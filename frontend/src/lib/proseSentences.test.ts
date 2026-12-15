import { describe, expect, it } from 'vitest';
import { firstProseSentence, lastProseSentence } from './proseSentences';

describe('prose sentences', () => {
  it('reads the first and last sentence across paragraphs and wrapped lines', () => {
    const markdown = '# Title\n\nSet the **listening\nchair** here. Then wait.\n\nCheck it. Run a [sweep](https://example.org) now.';
    expect(firstProseSentence(markdown)).toBe('Set the listening chair here.');
    expect(lastProseSentence(markdown)).toBe('Run a sweep now.');
  });

  it('treats a list item as its own passage', () => {
    const markdown = '- Level the brackets\n- Record any correction';
    expect(firstProseSentence(markdown)).toBe('Level the brackets');
    expect(lastProseSentence(markdown)).toBe('Record any correction');
  });

  it('skips code, tables and images, and has nothing to say when that is all there is', () => {
    const onlyStructure = '```python\nprint("hi")\n```\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n![Plan](plan.png)';
    expect(lastProseSentence(`The plan is below.\n\n${onlyStructure}`)).toBe('The plan is below.');
    expect(firstProseSentence(onlyStructure)).toBeNull();
    expect(lastProseSentence(onlyStructure)).toBeNull();
  });

  it('keeps cloze answers and author comments hidden, as the rendered note does', () => {
    const markdown = 'The answer is ||forty-two|a number|| today. %%check\nthis%%';
    expect(firstProseSentence(markdown)).toBe('The answer is … today.');
    expect(lastProseSentence(markdown)).toBe('The answer is … today.');
  });

  it('extends a fragment too short to read, and cuts a long one away from the neighbour', () => {
    expect(firstProseSentence('Yes. The bracket is level. Go on.')).toBe('Yes. The bracket is level.');
    const long = `Start ${'word '.repeat(100)}end.`;
    expect(firstProseSentence(long)).toMatch(/^Start .*…$/);
    expect(lastProseSentence(long)).toMatch(/^….*end\.$/);
  });
});
