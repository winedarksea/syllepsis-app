// Knowledge packs: what an export would hold (core's app/pack/export.rs rules: each note once, no
// hidden, trashed or skipped locked note), and an import that meets one note edited in this book.
export const SAVED_PACK_PATH = '/Users/reviewer/Packs/saved.synpack.json';
export const PICKED_PACK_PATH = '/Users/reviewer/Packs/field-handbook.synpack.json';

const PICKED_PACK_MANIFEST = {
  id: 'field-handbook', name: 'Field handbook', version: '1.1.0', description: 'Procedures shared between labs.', export_kind: 'pack',
};
const NEW_NOTE_TITLES = ['Cable labels', 'Booth ventilation', 'Wand batteries'];
const ALL_RESOLUTIONS = ['skip', 'overwrite', 'merge', 'commentary', 'duplicate'];

export function packHandlers(state) {
  const covers = (spec) => (note) => spec.export_all || note.categories.some((category) => spec.categories.includes(category));
  const exportedNotes = (spec) => state.liveNotes().filter(covers(spec)).filter((note) => !note.metadata.lifecycle?.hidden);
  return {
    'plugin:dialog|save': SAVED_PACK_PATH,
    preview_pack_export: ({ spec }) => {
      const covered = state.liveNotes().filter(covers(spec));
      const shown = exportedNotes(spec);
      const included = shown.filter((note) => spec.locked_note_handling === 'decrypt' || !note.pin_locked);
      return {
        notes: included.length,
        categories: new Set(included.flatMap((note) => note.categories)).size,
        locked_notes: shown.filter((note) => note.pin_locked).length,
        hidden_notes: covered.length - shown.length,
        commentary: 0,
      };
    },
    export_pack: ({ spec }) => {
      state.packExports.push(spec);
      return {
        manifest: { id: spec.id, name: spec.name, version: spec.version, description: spec.description, export_kind: spec.export_all ? 'book' : 'pack' },
        skippedLockedNotes: spec.locked_note_handling === 'skip' ? exportedNotes(spec).filter((note) => note.pin_locked).length : 0,
      };
    },
    preview_pack: () => {
      const [editedHere, unchanged] = state.liveNotes();
      const row = (id, title, status) => ({
        id, title, status, locked: false, available_resolutions: status === 'locally_modified' ? ALL_RESOLUTIONS : [],
      });
      return {
        manifest: PICKED_PACK_MANIFEST,
        notes: [
          ...NEW_NOTE_TITLES.map((title, index) => row(`new-pack-note-${index}`, title, 'new')),
          row(unchanged.id, unchanged.title, 'update'), row(editedHere.id, editedHere.title, 'locally_modified'),
        ],
        category_suggestions: [{ incoming: 'kit', suggested_local: 'equipment' }, { incoming: 'safety', suggested_local: null }],
      };
    },
    import_pack: ({ options }) => {
      state.packImports.push(options);
      return {
        imported: options.selected_note_ids, skipped_locally_modified: [], skipped_pin_locked: [], skipped_merge_unavailable: [],
        created_categories: ['safety'], overwritten: [], merged: [], commentary_created: [], duplicated: [],
      };
    },
  };
}
