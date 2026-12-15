// Open questions about two notes, mirroring core app::open_questions: a question is answered only
// while both of its notes are visible, and follows a merged note to its target. Scenarios read
// the stored questions on state.openQuestions.

const OPEN_QUESTION_TEXT_MAX_CHARS = 4000;
const ULID_LENGTH = 26;

const nowIso = () => new Date().toISOString();

function isVisible(note) {
  const lifecycle = note.metadata.lifecycle || {};
  return !note.pin_locked && !lifecycle.hidden && !lifecycle.archived && !lifecycle.exclude_from_search
    && (note.hidden_by_categories ?? []).length === 0;
}

function visibleNote(state, noteId) {
  const note = state.liveNotes().find((candidate) => candidate.id === noteId);
  return note && isVisible(note) ? note : null;
}

function visibleSide(state, side) {
  const currentId = state.resolveNoteLink(side.note_id);
  const note = currentId && visibleNote(state, currentId);
  if (!note) return null;
  return {
    note_id: note.id,
    title: note.title.trim() || note.body.split('\n')[0] || 'Untitled note',
    heading_slug: side.heading_slug,
    merged_from_note_id: state.isMergedAway(side.note_id) ? side.note_id : null,
  };
}

function shownQuestion(state, stored) {
  const first = visibleSide(state, stored.first);
  const second = visibleSide(state, stored.second);
  return first && second ? { ...stored, first, second } : null;
}

function checkedText(text) {
  const trimmed = text.trim();
  if (!trimmed) throw new Error('write the question before saving it');
  if (Array.from(trimmed).length > OPEN_QUESTION_TEXT_MAX_CHARS) {
    throw new Error(`a question can be at most ${OPEN_QUESTION_TEXT_MAX_CHARS} characters long`);
  }
  return trimmed;
}

function changeQuestion(state, id, change) {
  const index = state.openQuestions.findIndex((question) => question.id === id);
  if (index < 0 || !shownQuestion(state, state.openQuestions[index])) throw new Error(`there is no open question ${id}`);
  const changed = { ...state.openQuestions[index], ...change(state.openQuestions[index]) };
  state.openQuestions[index] = changed;
  return shownQuestion(state, changed);
}

function createQuestion(state, request, sequence) {
  const text = checkedText(request.text);
  if (request.first.note_id === request.second.note_id) throw new Error('a question needs two different notes');
  const [first, second] = [request.first, request.second].map((side) => {
    if (!visibleNote(state, side.note_id)) throw new Error(`note ${side.note_id} is not available for a question`);
    return { note_id: side.note_id, heading_slug: side.heading_slug?.trim() || null };
  });
  const createdAt = nowIso();
  const stored = {
    id: `01jq${String(sequence).padStart(ULID_LENGTH - 4, '0')}`,
    first, second, text, created_at: createdAt, updated_at: createdAt, resolved_at: null,
  };
  state.openQuestions.push(stored);
  return shownQuestion(state, stored);
}

export function openQuestionHandlers(state) {
  let createdCount = 0;
  return {
    // Newest first; ids are sequential, so they break a tie within one millisecond.
    list_open_questions: () => state.openQuestions
      .map((stored) => shownQuestion(state, stored))
      .filter(Boolean)
      .sort((left, right) => right.created_at.localeCompare(left.created_at) || right.id.localeCompare(left.id)),
    create_open_question: ({ request }) => createQuestion(state, request, ++createdCount),
    update_open_question_text: ({ id, text }) => {
      const newText = checkedText(text);
      return changeQuestion(state, id, (question) => (question.text === newText ? {} : { text: newText, updated_at: nowIso() }));
    },
    resolve_open_question: ({ id }) => changeQuestion(state, id, (question) => ({ resolved_at: question.resolved_at ?? nowIso() })),
    reopen_open_question: ({ id }) => changeQuestion(state, id, () => ({ resolved_at: null })),
    delete_open_question: ({ id }) => {
      changeQuestion(state, id, () => ({}));
      state.openQuestions = state.openQuestions.filter((question) => question.id !== id);
      return null;
    },
  };
}
