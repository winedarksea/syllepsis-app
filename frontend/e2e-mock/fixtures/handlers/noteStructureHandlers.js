// Split and extract, mirroring core (`app::commands::split`, `extract`, `split_points`): offsets
// arrive as UTF-8 bytes, the new note copies the original's categories and follows it in the
// book, the original's former followers move after the new note, and extract leaves a
// `[Title](syllepsis://note/<id>)` link where the moved text was.

const NOTE_LINK_URL_PREFIX = 'syllepsis://note/';
const ATX_HEADING = /^ {0,3}(#{1,6})[ \t]+(.*?)[ \t#]*$/;
const CODE_FENCE = /^ {0,3}(```|~~~)/;
const utf8Encoder = new TextEncoder();
/** Core's `UNTITLED_SOURCE_EXTRACT_TITLE`. */
const UNTITLED_SOURCE_EXTRACT_TITLE = 'Extract';

const extractFallbackTitle = (sourceTitle) => (
  sourceTitle.trim() ? `${sourceTitle.trim()} (extract)` : UNTITLED_SOURCE_EXTRACT_TITLE
);

const utf8Length = (text) => utf8Encoder.encode(text).length;

/** UTF-16 index of a UTF-8 byte offset into `text`. */
function utf16IndexOfUtf8Byte(text, byteOffset) {
  let bytesSoFar = 0;
  let index = 0;
  while (index < text.length && bytesSoFar < byteOffset) {
    const codePoint = text.codePointAt(index);
    bytesSoFar += utf8Length(String.fromCodePoint(codePoint));
    index += codePoint > 0xffff ? 2 : 1;
  }
  return index;
}

/** ATX headings outside code fences (core's pulldown-cmark also knows setext; fixtures don't use it). */
export function mockHeadingSplitPoints(body) {
  const points = [];
  let insideFence = false;
  let lineStart = 0;
  for (const line of body.split('\n')) {
    if (CODE_FENCE.test(line)) insideFence = !insideFence;
    const heading = insideFence ? null : ATX_HEADING.exec(line);
    if (heading && body.slice(0, lineStart).trim()) {
      points.push({ level: heading[1].length, text: heading[2], byte_start: utf8Length(body.slice(0, lineStart)) });
    }
    lineStart += line.length + 1;
  }
  return points;
}

function escapeLinkText(text) {
  return text.split(/\s+/).filter(Boolean).join(' ').replace(/[[\]\\]/g, '\\$&');
}

function nowIso() {
  return new Date().toISOString();
}

export function noteStructureHandlers(state) {
  /** A new note holding part of `original`, saved and placed right after it. */
  const storeDerivedNote = (original, title, body) => {
    const derived = {
      ...structuredClone(original),
      id: state.nextCreatedNoteId(),
      title,
      body,
      baseline_body: body,
      prior: { target: { note: original.id }, kind: 'new_paragraph' },
      sorted: original.sorted,
    };
    for (const follower of state.liveNotes().filter((note) => note.prior?.target?.note === original.id)) {
      follower.prior = { ...follower.prior, target: { note: derived.id } };
    }
    return state.storeNote(derived);
  };

  const storeShortenedOriginal = (original, body) => state.storeNote({
    ...original, body, baseline_body: body,
    metadata: { ...original.metadata, dates: { ...original.metadata.dates, updated: nowIso() } },
  });

  return {
    note_heading_split_points: ({ body }) => mockHeadingSplitPoints(body),

    split_note: ({ request }) => {
      const original = state.noteById(request.note_id);
      const splitAt = utf16IndexOfUtf8Byte(original.body, request.split_at);
      const textMatches = original.body.slice(0, splitAt).endsWith(request.expected_text_before_split)
        && original.body.slice(splitAt).startsWith(request.expected_text_after_split);
      if (!textMatches) {
        throw new Error('the note changed since the split point was chosen, so nothing was split; choose where to split again');
      }
      const title = request.second_title?.trim() || `${original.title} (split)`;
      const second = storeDerivedNote(original, title, original.body.slice(splitAt).trimStart());
      const first = storeShortenedOriginal(original, original.body.slice(0, splitAt).trimEnd());
      return { first, second, placement_warnings: [] };
    },

    extract_note_range: ({ request }) => {
      const original = state.noteById(request.note_id);
      const start = utf16IndexOfUtf8Byte(original.body, request.range_start);
      const end = utf16IndexOfUtf8Byte(original.body, request.range_end);
      const selected = original.body.slice(start, end);
      if (selected !== request.expected_text) {
        throw new Error('the note changed since the text was selected, so nothing was extracted; select it again');
      }
      if (!selected.trim()) throw new Error('select some text to extract');
      const movedStart = start + (selected.length - selected.trimStart().length);
      const movedEnd = end - (selected.length - selected.trimEnd().length);
      const title = request.new_title?.trim() || extractFallbackTitle(original.title);
      const extracted = storeDerivedNote(original, title, original.body.slice(movedStart, movedEnd));
      const link = `[${escapeLinkText(title)}](${NOTE_LINK_URL_PREFIX}${extracted.id})`;
      const source = storeShortenedOriginal(
        original, original.body.slice(0, movedStart) + link + original.body.slice(movedEnd),
      );
      return { source, extracted, placement_warnings: [] };
    },
  };
}
