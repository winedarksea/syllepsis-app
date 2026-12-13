// "Sound localization": the external reviewer's sample book (UX review 2026-12-12). A research
// journal note with 20 "Trial N" sections where "mounting angle" appears only in Trials 14 and
// 17, a reference, method notes and to-dos in several workflow states. Scenarios use it for
// passage search, reading trail and task views.
import { buildCategoryListings, createNoteFactory } from '../noteFactory.js';

export const SOUND_LOCALIZATION_BOOK_PATH = '/Users/me/Books/sound-localization';
export const JOURNAL_NOTE_TITLE = 'Sound localization journal';
export const JOURNAL_TRIAL_COUNT = 20;
export const MOUNTING_ANGLE_PHRASE = 'mounting angle';
export const TRIALS_MENTIONING_MOUNTING_ANGLE = Object.freeze([14, 17]);

const SOUND_LOCALIZATION_FIRST_FIXTURE_DAY = Date.UTC(2026, 9, 6);
const FIRST_TRIAL_DAY_OF_NOVEMBER = 2;
const PARTICIPANT_COUNT = 4;
const AZIMUTH_STEP_DEGREES = 15;
const AZIMUTH_STEPS_PER_SWEEP = 12;
const ELEVATIONS_DEGREES = [0, 10, -10, 20];
const ROOMS = ['the anechoic booth', 'the treated listening room', 'the untreated seminar room'];
const OBSERVATIONS = [
  'Front-back confusions clustered near the median plane, as expected without head movement.',
  'Responses were faster once the participant was allowed to turn their head between stimuli.',
  'Low-pass noise bursts produced noticeably larger lateral errors than broadband clicks.',
  'Two responses were discarded because the pointer slipped off the response arc.',
  'The participant reported the sources as "inside the head" for the first few stimuli.',
];
const MEAN_ERROR_BASE_DEGREES = 6;
const MEAN_ERROR_SPREAD_DEGREES = 7;
// Coprime with the spread, so consecutive trials cycle through every error value.
const MEAN_ERROR_STEP_PER_TRIAL_DEGREES = 3;

const MOUNTING_ANGLE_PARAGRAPHS = {
  14: `The left speaker bracket had slipped overnight. Its ${MOUNTING_ANGLE_PHRASE} was about 4° below horizontal, which would explain the downward bias in elevation answers. Re-levelled it before the second block.`,
  17: `Checked the ${MOUNTING_ANGLE_PHRASE} again after Trial 14: all brackets level to within 0.5°. The remaining elevation bias must come from the response arc, not the speakers.`,
};

function trialSection(trialNumber) {
  const participant = `P0${(trialNumber % PARTICIPANT_COUNT) + 1}`;
  const azimuth = ((trialNumber * AZIMUTH_STEP_DEGREES) % (AZIMUTH_STEP_DEGREES * AZIMUTH_STEPS_PER_SWEEP)) - 90;
  const elevation = ELEVATIONS_DEGREES[trialNumber % ELEVATIONS_DEGREES.length];
  const room = ROOMS[trialNumber % ROOMS.length];
  const observation = OBSERVATIONS[trialNumber % OBSERVATIONS.length];
  const meanError = MEAN_ERROR_BASE_DEGREES + ((trialNumber * MEAN_ERROR_STEP_PER_TRIAL_DEGREES) % MEAN_ERROR_SPREAD_DEGREES);
  const paragraphs = [
    `## Trial ${trialNumber}`,
    `2026-11-${String(FIRST_TRIAL_DAY_OF_NOVEMBER + trialNumber).padStart(2, '0')} · ${participant} in ${room}. Target azimuth ${azimuth}°, elevation ${elevation}°, 40 stimuli per block.`,
    observation,
  ];
  if (MOUNTING_ANGLE_PARAGRAPHS[trialNumber]) paragraphs.push(MOUNTING_ANGLE_PARAGRAPHS[trialNumber]);
  paragraphs.push(`Mean absolute error: ${meanError}°. Raw responses saved as \`trial-${String(trialNumber).padStart(2, '0')}.csv\`.`);
  return paragraphs.join('\n\n');
}

export function buildSoundLocalizationJournalBody() {
  const introduction = 'Running log of the localization trials. Each trial uses the 12-speaker arc; see [Blauert, Spatial Hearing](https://mitpress.mit.edu/) for the response method. Directions are azimuth θ (−90° left … +90° right) and elevation φ.';
  const sections = Array.from({ length: JOURNAL_TRIAL_COUNT }, (_, index) => trialSection(index + 1));
  return [introduction, ...sections].join('\n\n') + '\n';
}

export function buildSoundLocalizationBook() {
  const categories = buildCategoryListings([
    ['journal', 'Journal', 1, null], ['methods', 'Methods', 1, null],
    ['equipment', 'Equipment', 2, 'methods'], ['analysis', 'Analysis', 1, null],
    ['references', 'References', 1, null],
  ]);
  const makeNote = createNoteFactory({ noteIdPrefix: 'sound', firstFixtureDayUtcMilliseconds: SOUND_LOCALIZATION_FIRST_FIXTURE_DAY });
  const notes = [
    makeNote(JOURNAL_NOTE_TITLE, ['journal'], buildSoundLocalizationJournalBody(), { kind: 'narrative', starred: true, summary: 'Twenty localization trials with setup, observations and error.' }),
    makeNote('Speaker arc geometry', ['methods', 'equipment'], 'Twelve speakers on a 1.5 m radius arc, 15° apart, at ear height. Each speaker is aimed at the centre of the head position.\n\n| Speaker | Azimuth |\n|---|---|\n| S1 | −90° |\n| S7 | 0° |\n| S12 | +75° |', { kind: 'procedure' }),
    makeNote('Response method', ['methods'], 'Participants point a tracked wand at the perceived source; the wand azimuth and elevation are logged at the button press.', { kind: 'procedure' }),
    makeNote('Interaural time difference', ['analysis'], 'For low frequencies the dominant lateral cue is the interaural time difference, at most about 0.7 ms for an adult head.', { kind: 'factual_claim' }),
    makeNote('Elevation bias hypothesis', ['analysis'], 'The downward bias may come from the response arc sitting slightly below eye level, not from the speakers.', { kind: 'hypothesis' }),
    makeNote('Blauert — Spatial Hearing', ['references'], 'Blauert, J. (1997). *Spatial Hearing: The Psychophysics of Human Sound Localization*. MIT Press.\n\nChapter 2 covers localization blur; the pointing method follows section 2.1.', { kind: 'reference', summary: 'Standard reference for localization blur and response methods.' }),
    makeNote('', [], 'Maybe repeat the low-pass condition with head tracking enabled?', { sorted: false, kind: 'idea' }),
    makeNote('Check speaker bracket torque', ['equipment'], 'Which torque should the brackets be tightened to? The datasheet only gives a maximum.', { sorted: false, kind: 'todo', status: 'needs_clarification' }),
    makeNote('Order replacement foam wedges', ['equipment'], 'Two wedges near S4 are crushed.', { sorted: false, kind: 'todo', status: 'open', due: '2026-12-16' }),
    makeNote('Calibrate SPL meter', ['equipment'], 'Use the 94 dB calibrator before the next block.', { sorted: false, kind: 'todo', status: 'active', kanban: { assignee: 'Colin', magnitude: 1 } }),
    makeNote('Write up the elevation bias', ['analysis'], '- [x] Collect trial errors\n- [ ] Plot error by elevation\n- [ ] Draft paragraph for the report', { sorted: false, kind: 'todo' }),
    makeNote('Re-level the response arc', ['equipment'], 'Done after Trial 17.', { sorted: false, kind: 'todo', status: 'done' }),
    makeNote('Pilot session notes', ['journal'], 'Pilot with two lab members. The arc felt too close; moved participants back 10 cm.', { sorted: false, kind: 'note' }),
  ];
  return {
    info: { name: 'Sound localization', path: SOUND_LOCALIZATION_BOOK_PATH, book_id: 'book-sound-localization', open_warning: null, sync_notice: null },
    tracked: {
      name: 'Sound localization', path: SOUND_LOCALIZATION_BOOK_PATH, available: true, status: null,
      git: { is_repository: false, branch: null },
      cloud: { active_provider: 'google_drive', active_provider_display_name: 'Google Drive', known_provider_ids: ['google_drive'] },
    },
    categories,
    notes,
  };
}
