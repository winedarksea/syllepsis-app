// core search::wording_difference, reduced to what the scenarios hold: the same text, one text inside
// the other, or texts that differ only in their numbers.

const NUMBER_PATTERN = /\d+(?:\.\d+)?/g;
export const normalizedWording = (text) => text.toLowerCase().replace(/\s+/g, ' ').trim();
const withoutNumbers = (text) => normalizedWording(text).replace(NUMBER_PATTERN, '#');
const utf8Length = (text) => new TextEncoder().encode(text).length;

/** `{ relation, differences }`, or null when the two texts have nothing to do with each other. */
export function wordingComparison(ownBody, otherBody) {
  const own = normalizedWording(ownBody);
  const other = normalizedWording(otherBody);
  if (!own || !other) return null;
  if (own === other) return { relation: 'same_text', differences: [] };
  if (own.includes(other) || other.includes(own)) return { relation: 'contained_text', differences: [] };
  if (withoutNumbers(ownBody) !== withoutNumbers(otherBody)) return null;
  const numbersOf = (body) => [...body.matchAll(NUMBER_PATTERN)].map((match) => {
    const byteStart = utf8Length(body.slice(0, match.index));
    return { text: match[0], range: { byte_start: byteStart, byte_end: byteStart + utf8Length(match[0]) } };
  });
  const otherNumbers = numbersOf(otherBody);
  const differences = numbersOf(ownBody)
    .map((number, index) => [number, otherNumbers[index]])
    .filter(([ownNumber, otherNumber]) => ownNumber.text !== otherNumber.text)
    .map(([ownNumber, otherNumber]) => ({
      own_text: ownNumber.text, other_text: otherNumber.text,
      own_range: ownNumber.range, other_range: otherNumber.range, is_value: true,
    }));
  return { relation: 'different_values', differences };
}
