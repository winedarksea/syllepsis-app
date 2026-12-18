import { passageFingerprint } from '../lib/passageFingerprint';
import type { SearchPassageLocation } from '../lib/searchPassageRange';

const utf8Encoder = new TextEncoder();

/** Where `text`'s `occurrence`-th appearance in `body` is, as core sends it (UTF-8 bytes and the
 * fingerprint of the text there). */
export function passageLocationOf(body: string, text: string, occurrence = 0): SearchPassageLocation {
  let index = -1;
  for (let seen = 0; seen <= occurrence; seen++) index = body.indexOf(text, index + 1);
  if (index < 0) throw new Error(`"${text}" does not occur ${occurrence + 1} times in the body`);
  const byteStart = utf8Encoder.encode(body.slice(0, index)).length;
  const range = { byte_start: byteStart, byte_end: byteStart + utf8Encoder.encode(text).length };
  return { range, fingerprint: passageFingerprint(text) };
}
