// What a note body looks like after a write/read round trip through core's frontmatter file
// format (`split_frontmatter` re-joins `str::lines()`): one trailing newline is dropped and CRLF
// line ends become LF. The editor compares a save's returned body against the text it sent to
// detect a CRDT merge; comparing raw text made a body ending in a newline look merged.

export function bodyAsStoredOnDisk(body: string): string {
  const lines = body.split('\n');
  if (lines[lines.length - 1] === '') lines.pop();
  return lines.map((line) => (line.endsWith('\r') ? line.slice(0, -1) : line)).join('\n');
}
