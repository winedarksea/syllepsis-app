import assert from 'node:assert/strict';
import test from 'node:test';
import {
  JOURNAL_NOTE_TITLE, JOURNAL_TRIAL_COUNT, SOUND_LOCALIZATION_BOOK_PATH,
} from '../e2e-mock/fixtures/books/soundLocalizationBook.js';
import { openMockBook } from './e2eMockTestBook.ts';

// The mocked split / extract commands behind the split-extract scenario: same offsets (UTF-8
// bytes), placement and link as core, and no text lost.

async function openJournal() {
  const mock = openMockBook(SOUND_LOCALIZATION_BOOK_PATH);
  await mock.ready;
  const journal = mock.state.liveNotes().find((note: { title: string }) => note.title === JOURNAL_NOTE_TITLE);
  return { ...mock, journal };
}

test('mock heading split points list every trial heading with UTF-8 offsets', async () => {
  const { call, journal } = await openJournal();
  const points = await call('note_heading_split_points', { body: journal.body });
  assert.equal(points.length, JOURNAL_TRIAL_COUNT);
  const bodyBytes = new TextEncoder().encode(journal.body);
  const trial14 = points.find((point: { text: string }) => point.text === 'Trial 14');
  assert.ok(new TextDecoder().decode(bodyBytes.slice(trial14.byte_start)).startsWith('## Trial 14'));
});

test('mock split before a heading keeps all text and places the tail after the original', async () => {
  const { call, state, journal } = await openJournal();
  const original = journal.body;
  const points = await call('note_heading_split_points', { body: original });
  const trial14 = points.find((point: { text: string }) => point.text === 'Trial 14');
  const trial14Index = original.indexOf('## Trial 14');
  const request = {
    note_id: journal.id, split_at: trial14.byte_start, second_title: 'Trials 14–20',
    expected_text_before_split: original.slice(0, trial14Index), expected_text_after_split: '## Trial 14',
  };
  await assert.rejects(call('split_note', { request: { ...request, expected_text_after_split: '## Trial 15' } }), /changed/);
  const result = await call('split_note', { request });
  assert.ok(result.second.body.startsWith('## Trial 14'));
  // Only the whitespace at the cut is trimmed, as core does.
  assert.equal(`${result.first.body}\n\n${result.second.body}`, original);
  assert.deepEqual(state.noteById(result.second.id).prior, { target: { note: journal.id }, kind: 'new_paragraph' });
});

test('mock extract leaves a link, moves exactly the trimmed range and refuses a stale selection', async () => {
  const { call, journal } = await openJournal();
  const original = journal.body;
  const selected = '\n\n## Trial 17';
  const start = original.indexOf(selected);
  const encode = (text: string) => new TextEncoder().encode(text).length;
  const request = {
    note_id: journal.id, range_start: encode(original.slice(0, start)), range_end: encode(original.slice(0, start + selected.length)),
    expected_text: selected, new_title: 'Trial 17',
  };
  await assert.rejects(call('extract_note_range', { request: { ...request, expected_text: 'something else' } }), /changed/);

  const result = await call('extract_note_range', { request });
  assert.equal(result.extracted.body, '## Trial 17');
  const link = `[Trial 17](syllepsis://note/${result.extracted.id})`;
  assert.equal(result.source.body.replace(link, result.extracted.body), original);
});
