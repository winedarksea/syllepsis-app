// Worlds: Earth with crowded pins (two notes at one point, five around North America) and an
// image world, so the map, pin groups, list and world picker all have something to show.
const EARTH_WORLD = { id: 'earth', display_name: 'Earth', kind: 'geo' };
const GALLERY_WORLD = { id: 'gallery', display_name: 'Gallery floor plan', kind: 'image', intrinsic_dimensions: [1200, 620] };

const DENVER = { kind: 'geo', lat: 39.74, lon: -104.99 };

function notePin(id, title, point) {
  return { target: { kind: 'note', id, title }, point };
}

function categoryPin(name, point) {
  return { target: { kind: 'category', name }, point };
}

const EARTH_PINS = [
  notePin('world-denver', 'Denver field notes', DENVER),
  notePin('world-union-station', 'Union Station sketches', DENVER),
  categoryPin('Pacific coast', { kind: 'geo', lat: 36.6, lon: -121.9 }),
  notePin('world-chicago', 'Chicago riverwalk', { kind: 'geo', lat: 41.88, lon: -87.63 }),
  notePin('world-manhattan', 'Manhattan in winter', { kind: 'geo', lat: 40.78, lon: -73.97 }),
  notePin('world-porto', 'Letters from Porto', { kind: 'geo', lat: 41.15, lon: -8.61 }),
  notePin('world-tokyo', 'Tokyo gardens', { kind: 'geo', lat: 35.68, lon: 139.69 }),
  notePin('world-buenos-aires', 'Buenos Aires cafés', { kind: 'geo', lat: -34.6, lon: -58.38 }),
  categoryPin('Harbor walks', { kind: 'geo', lat: -33.86, lon: 151.21 }),
  notePin('world-kigali', 'Kigali market', { kind: 'geo', lat: -1.95, lon: 30.06 }),
];

const OVERLAYS = {
  earth: { world: EARTH_WORLD, pins: EARTH_PINS, regions: [] },
  gallery: {
    world: GALLERY_WORLD,
    pins: [notePin('world-atrium', 'Atrium light', { kind: 'plane', x: 0.55, y: 0.65 })],
    regions: [{
      category: 'Studio',
      anchor: { kind: 'plane', x: 0.2, y: 0.25 },
      region: { shape: 'bounding_box', x: 0.06, y: 0.1, width: 0.3, height: 0.3 },
    }],
  },
};

export function worldHandlers() {
  return {
    list_worlds: [EARTH_WORLD, GALLERY_WORLD],
    world_overlay: ({ worldId }) => {
      const overlay = OVERLAYS[worldId];
      if (!overlay) throw new Error(`world '${worldId}' not found`);
      return overlay;
    },
    world_backdrop: null,
  };
}
