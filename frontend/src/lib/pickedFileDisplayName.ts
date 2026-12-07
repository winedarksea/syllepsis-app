// A short name for a file the user picked, for notices. Desktop dialogs return paths; Android
// returns content:// URIs whose last segment is percent-encoded (DocumentsUI encodes the whole
// document id, e.g. `raw%3A%2Fstorage%2F…%2Fnotes.txt`), so decode before taking the last part.
export function pickedFileDisplayName(picked: string): string {
  const lastSegment = (raw: string) => raw.split(/[\\/]/).pop() || raw;
  if (!picked.startsWith('content://')) return lastSegment(picked);
  const encodedId = picked.split('/').pop() ?? picked;
  try {
    return lastSegment(decodeURIComponent(encodedId));
  } catch {
    return encodedId;
  }
}
