// "House Notes": a book-refining author's notes on designing a passive house. Covers nested
// categories, a long note with every markdown feature, unplaced notes, to-dos and statuses.
import { buildCategoryListings, createNoteFactory } from '../noteFactory.js';

export const HOUSE_NOTES_BOOK_PATH = '/Users/me/Books/house-notes';
const HOUSE_NOTES_FIRST_FIXTURE_DAY = Date.UTC(2026, 10, 1);

const PASSIVE_HOUSE_FUNDAMENTALS_BODY = `A passive house keeps a steady indoor temperature with very little active heating or cooling. The approach rests on five ideas that reinforce each other: continuous insulation, an airtight envelope, high-performance windows, heat-recovery ventilation, and the removal of thermal bridges.

## Why it matters

Getting the envelope right is far cheaper during construction than afterwards. Digging a slightly bigger hole for the foundation costs little; bringing a crew back to rework walls around finished wiring and plumbing costs a great deal.

- **Continuous insulation** wraps the structure without gaps.
- **Airtightness** is tested with a blower door at ≤ 0.6 ACH50.
- **Ventilation** uses an HRV or ERV with a recovery efficiency above 80%.

> Spend money on the things you appreciate and on things that will save you money long term.

### Targets

| Element | Target U-value | Notes |
|---|---|---|
| Walls | 0.10–0.15 W/m²K | Exterior mineral wool |
| Roof | 0.10 W/m²K | Vented cold roof |
| Windows | ≤ 0.80 W/m²K | Triple glazed, warm-edge spacers |

See also the notes on #insulation and #windows. The key number to remember is ||15 kWh/m² per year|| for space heating demand.

1. Model the building in PHPP early.
2. Fix the form factor before detailing.
3. Review every penetration with the site lead.

\`\`\`python
def heat_loss(u_value, area, delta_t):
    return u_value * area * delta_t  # watts
\`\`\`

- [ ] Confirm blower-door contractor
- [x] Order PHPP licence
`;

export function buildHouseNotesBook() {
  const categories = buildCategoryListings([
    ['principles', 'Design Principles', 1, null], ['envelope', 'Building Envelope', 1, null],
    ['insulation', 'Insulation', 2, 'envelope'], ['windows', 'Windows and Doors', 2, 'envelope'],
    ['garden', 'Sunken Garden', 1, null], ['hottub', 'Hot Tub', 2, 'garden'],
    ['mechanical', 'Mechanical Systems', 1, null], ['budget', 'Budget', 1, null],
  ]);
  const makeNote = createNoteFactory({ noteIdPrefix: 'note', firstFixtureDayUtcMilliseconds: HOUSE_NOTES_FIRST_FIXTURE_DAY });
  const notes = [
    makeNote('Function over form', ['principles'], 'Include beauty, but do not splash out unless it adds long-term value. We have a beautiful mosaic on the entryway floor; I do not think anyone has ever noticed it.', { starred: true, priority: 'core', kind: 'principle', summary: 'Beauty is welcome; expense needs a lasting reason.' }),
    makeNote('Get it right the first time', ['principles'], 'Remodelling is much more expensive than building well once. These are the biggest expenses in most people\'s lives, and they deserve to be thought through in advance.', { kind: 'principle' }),
    makeNote('Private spaces can be small', ['principles'], 'Community spaces should be large and open. Private rooms do not need to be big; sound insulation, air quality and proper lighting matter more.', { kind: 'preference' }),
    makeNote('Passive house fundamentals', ['envelope', 'insulation'], PASSIVE_HOUSE_FUNDAMENTALS_BODY, { summary: 'The five reinforcing ideas behind a passive envelope, with target values.', starred: true, kind: 'reference' }),
    makeNote('Exterior mineral wool', ['insulation'], 'Mineral wool boards outside the sheathing keep the structure warm and dry. They are vapour-open, fire resistant and do not shrink.\n\nUse two staggered layers so the joints never line up.', { kind: 'factual_claim' }),
    makeNote('Structural thermal breaks', ['insulation'], 'Foam inserts in the concrete where balconies and the hot tub wall meet the main slab. Arches or triangles may tile more easily than squares.', { join: 'bullet_point', kind: 'idea' }),
    makeNote('Triple glazing on the north face', ['windows'], 'North-facing windows lose the most heat and gain the least. Keep them small and triple glazed with warm-edge spacers.', { kind: 'rule_or_requirement' }),
    makeNote('Exterior shading', ['windows'], 'Fixed overhangs sized for the summer solstice; operable blinds on the west side.', {}),
    makeNote('Garden as a security barrier', ['garden'], 'The largest windows and doors on all three floors face the sunken garden, so the garden wall also acts as a barrier.\n\nRaised beds form the upper railing, with a gap near the chimney and hoist.', { summary: 'Sunken garden doubles as a perimeter.' }),
    makeNote('Catch and reuse water', ['garden'], 'Collect runoff in a pond or cistern for irrigation. Needs rust-proof anchors embedded in the concrete for a mosquito net.', { kind: 'idea' }),
    makeNote('Hot tub wall construction', ['hottub'], 'A simple concrete wall with foam thermal breaks. Use corrosion-resistant rebar: a mix of stainless, fibreglass and basalt, never epoxy coated.', { kind: 'procedure' }),
    makeNote('Heat-recovery ventilation', ['mechanical'], 'One central HRV with short, straight duct runs. Supply to bedrooms and living spaces, extract from kitchen and baths.', {}),
    makeNote('Ask the engineer about basalt rebar', [], 'Is basalt acceptable for vertical elements, or only slabs and the driveway?', { sorted: false, kind: 'todo', status: 'open', due: '2026-12-18', priority: 'important' }),
    makeNote('Compare window quotes', ['windows', 'budget'], 'Three quotes are in. Normalise by U-value and installed cost per square metre before deciding.', { sorted: false, kind: 'todo', status: 'active', due: '2026-12-14', kanban: { assignee: 'Colin', magnitude: 3 } }),
    makeNote('', [], 'Could the garden design be convertible to a swimming pool later? Would need the slab thickness decided now.', { sorted: false, kind: 'idea' }),
    makeNote('Radiant floor in the baths only', ['mechanical'], 'Small electric mats under tile in the bathrooms; the rest of the house should not need it.', { sorted: false, kind: 'hypothesis', starred: true }),
    makeNote('Book the blower-door test', ['envelope'], 'Schedule before drywall so leaks can still be sealed.', { sorted: false, kind: 'todo', status: 'done' }),
    makeNote('Driveway fibre-mix concrete', ['budget'], 'Fibre mix looks good almost anywhere exterior. Get a price for the driveway and garden paths.', { sorted: false, kind: 'note', status: 'deferred' }),
  ];
  return {
    info: { name: 'House Notes', path: HOUSE_NOTES_BOOK_PATH, book_id: 'book-house-notes', open_warning: null, sync_notice: null },
    tracked: {
      name: 'House Notes', path: HOUSE_NOTES_BOOK_PATH, available: true, status: null,
      git: { is_repository: true, branch: 'main' },
      cloud: { active_provider: null, active_provider_display_name: null, known_provider_ids: [] },
    },
    categories,
    notes,
  };
}
