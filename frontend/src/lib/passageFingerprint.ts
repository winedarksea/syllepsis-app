// Core's `passage_fingerprint` (search/results.rs): 32-bit FNV-1a over UTF-8 bytes. A change
// detector for a search passage's body range, not a security hash. No imports, so the e2e mock's
// search fixtures can compute it too.

const utf8Encoder = new TextEncoder();
const FNV_OFFSET_BASIS = 0x811c9dc5;
const FNV_PRIME = 0x01000193;

export function passageFingerprint(text: string): number {
  let hash = FNV_OFFSET_BASIS;
  for (const byte of utf8Encoder.encode(text)) hash = Math.imul(hash ^ byte, FNV_PRIME) >>> 0;
  return hash;
}
