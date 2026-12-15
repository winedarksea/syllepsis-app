// Reading order of the open book, derived from prior edges the way core's book renderer does:
// categories in sidebar order, each followed by the notes attached to it, each note followed by
// the notes placed after it. Recomputed on every call so placement changes show up at once.

export function categoryDepth(categories, category) {
  let depth = 0;
  let parentName = category.parent;
  while (parentName) {
    depth += 1;
    parentName = categories.find((candidate) => candidate.name === parentName)?.parent ?? null;
  }
  return depth;
}

function priorCategory(note) {
  return note.prior?.target?.category ?? null;
}

export function priorNoteId(note) {
  return note.prior?.target?.note ?? null;
}

/** Sorted notes grouped under their chapter, in reading order. */
export function orderedChapters(book) {
  const sortedNotes = book.notes.filter((note) => note.sorted);
  const appendWithFollowers = (note, into, visited) => {
    if (visited.has(note.id)) return;
    visited.add(note.id);
    into.push(note);
    for (const follower of sortedNotes.filter((candidate) => priorNoteId(candidate) === note.id))
      appendWithFollowers(follower, into, visited);
  };
  const visited = new Set();
  return book.categories.map((category) => {
    const chapterNotes = [];
    for (const note of sortedNotes.filter((candidate) => priorCategory(candidate) === category.name))
      appendWithFollowers(note, chapterNotes, visited);
    return { category, notes: chapterNotes };
  });
}

export function sortedNotesInReadingOrder(book) {
  return orderedChapters(book).flatMap((chapter) => chapter.notes);
}

/** The chapter a sorted note sits in, as a heading path for placement previews. */
export function chapterPathOf(book, noteId) {
  const chapter = orderedChapters(book).find((candidate) => candidate.notes.some((note) => note.id === noteId));
  return chapter ? [chapter.category.long_name] : [];
}

/** book_view: RenderItem[] (headings and rendered notes). */
export function buildBookView(book) {
  const items = [];
  for (const { category, notes } of orderedChapters(book)) {
    items.push({
      kind: 'heading', level: category.heading_level, depth: categoryDepth(book.categories, category),
      text: category.long_name, category: category.name,
    });
    for (const note of notes) {
      // Core blanks a PIN-locked note's text here even in an unlocked session; only the title stays.
      items.push({
        kind: 'note', id: note.id, title: note.title,
        summary: note.pin_locked ? '' : note.summary, body: note.pin_locked ? '' : note.body,
        join: note.prior.kind, list_depth: 0, indented: false, numbered: false, pin_locked: note.pin_locked,
      });
    }
  }
  return items;
}

/** The note and every note placed (transitively) after it: core's "own chain", which can never
 *  be a placement anchor for the note without making it follow itself. */
export function noteAndDescendantIds(book, noteId) {
  const chainIds = new Set([noteId]);
  const pending = [noteId];
  while (pending.length) {
    const priorId = pending.pop();
    for (const follower of book.notes) {
      if (priorNoteId(follower) === priorId && !chainIds.has(follower.id)) {
        chainIds.add(follower.id);
        pending.push(follower.id);
      }
    }
  }
  return chainIds;
}
