// Client-minted ULIDs, for writes the backend must recognise when they are retried (the
// follow-up of "Finish and create follow-up"): the id is fixed before the first attempt, so a
// resend names the same note. Same shape core's `NoteId` accepts as a ulid tail: 26 lowercase
// Crockford base32 characters, a 48-bit millisecond timestamp then 80 random bits.

const CROCKFORD_BASE32_ALPHABET = '0123456789abcdefghjkmnpqrstvwxyz';
const BITS_PER_CHARACTER = 5;
const TIMESTAMP_CHARACTERS = 10;
const RANDOM_CHARACTERS = 16;
const CHARACTER_VALUES = 2 ** BITS_PER_CHARACTER;

/** A new lowercase ULID. `nowMilliseconds` is injectable for tests. */
export function mintUlid(nowMilliseconds: number = Date.now()): string {
  let timestampPart = '';
  let remainingTime = Math.floor(nowMilliseconds);
  for (let position = 0; position < TIMESTAMP_CHARACTERS; position += 1) {
    timestampPart = CROCKFORD_BASE32_ALPHABET[remainingTime % CHARACTER_VALUES] + timestampPart;
    remainingTime = Math.floor(remainingTime / CHARACTER_VALUES);
  }
  // One random byte per character, reduced to 5 bits: 256 is a multiple of 32, so unbiased.
  const randomBytes = crypto.getRandomValues(new Uint8Array(RANDOM_CHARACTERS));
  const randomPart = Array.from(randomBytes, (byte) => CROCKFORD_BASE32_ALPHABET[byte % CHARACTER_VALUES]).join('');
  return timestampPart + randomPart;
}
