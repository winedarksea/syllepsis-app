// What a note body looks like after a write/read round trip through core's frontmatter file
// format. `serialize_note` always terminates the body and `split_frontmatter` drops exactly that
// one terminator, so trailing newlines survive; only CRLF line ends become LF (`str::lines()`).
// The editor compares a save's returned body against the text it sent to detect a CRDT merge.

export function bodyAsStoredOnDisk(body: string): string {
  return body.replace(/\r\n/g, '\n');
}
