import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { api } from '../lib/api';
import { requestConfirmation } from '../lib/confirmDialogStore';
import { useStore } from '../lib/store';
import { Dialog } from '../components/Dialog';
import { Icon } from '../components/Icon';
import { useDiscardGuardedClose } from '../components/useDiscardGuardedClose';
import { OverflowMenu, type OverflowMenuAnyEntry } from '../components/OverflowMenu';
import { PageHeader } from '../components/PageHeader';
import type { NoteDto, Overlay, World } from '../types';
import { WorldStage } from './WorldStage';
import './WorldView.css';

const IMAGE_FILTER = [{ name: 'Images', extensions: ['png', 'jpg', 'jpeg', 'gif', 'webp', 'svg'] }];
const EARTH_WORLD_ID = 'earth';
const DISCARD_NEW_WORLD_MESSAGE = 'Discard the world you started setting up?';

function lastWorldKey(bookPath: string | undefined): string | null {
  return bookPath ? `syllepsis.lastWorld.${bookPath}` : null;
}

export function WorldView() {
  const {
    activeWorld, setActiveWorld, openEditor, setActiveCategory, setView, book,
  } = useStore();
  const [worlds, setWorlds] = useState<World[]>([]);
  const [overlay, setOverlay] = useState<Overlay | null>(null);
  const [backdrop, setBackdrop] = useState<string | null>(null);
  const [showCreate, setShowCreate] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const reloadWorlds = useCallback(async (preferredWorldId?: string) => {
    const loadedWorlds = await api.listWorlds();
    setWorlds(loadedWorlds);
    const storageKey = lastWorldKey(book?.path);
    const lastViewed = storageKey ? localStorage.getItem(storageKey) : null;
    const nextWorld = preferredWorldId
      ?? activeWorld
      ?? (lastViewed && loadedWorlds.some((world) => world.id === lastViewed) ? lastViewed : null)
      ?? loadedWorlds.find((world) => world.kind === 'geo')?.id
      ?? loadedWorlds[0]?.id
      ?? null;
    if (nextWorld) setActiveWorld(nextWorld);
  }, [activeWorld, book?.path, setActiveWorld]);

  useEffect(() => {
    // Initial asynchronous load for the selected book.
    reloadWorlds().catch((caught) => setError(String(caught)));
  }, [reloadWorlds]);

  useEffect(() => {
    if (!activeWorld) return;
    // Clear stale geometry before the new world arrives.
    setOverlay(null);
    // Cancelled on world switch: a slow response for a previously selected world must not
    // replace the geometry of the world the user is looking at now.
    let superseded = false;
    Promise.all([api.worldOverlay(activeWorld), api.worldBackdrop(activeWorld)])
      .then(([loadedOverlay, loadedBackdrop]) => {
        if (superseded) return;
        setOverlay(loadedOverlay);
        setBackdrop(loadedBackdrop);
        setError(null);
      })
      .catch((caught) => {
        if (!superseded) setError(String(caught));
      });
    const storageKey = lastWorldKey(book?.path);
    if (storageKey) localStorage.setItem(storageKey, activeWorld);
    return () => { superseded = true; };
  }, [activeWorld, book?.path]);

  const selectedWorld = worlds.find((world) => world.id === activeWorld);
  const gridStorageKey = book && activeWorld
    ? `syllepsis.worldGrid.${book.path}.${activeWorld}`
    : null;
  const [showGrid, setShowGrid] = useState(false);
  useEffect(() => {
    // Grid preference is external persisted state keyed by book/world.
    setShowGrid(gridStorageKey ? localStorage.getItem(gridStorageKey) === 'true' : false);
  }, [gridStorageKey]);

  const toggleGrid = () => {
    const next = !showGrid;
    setShowGrid(next);
    if (gridStorageKey) localStorage.setItem(gridStorageKey, String(next));
  };

  // Picker lists full world names so adding worlds never widens the toolbar. New world is
  // repeated here because the toolbar action hides when large text leaves no room for it.
  const worldPickerItems: OverflowMenuAnyEntry[] = [
    ...worlds.map((world): OverflowMenuAnyEntry => ({
      type: 'radio',
      key: world.id,
      label: world.display_name,
      checked: world.id === activeWorld,
      onSelect: () => setActiveWorld(world.id),
    })),
    { type: 'separator', key: 'create-separator' },
    { key: 'create-world', label: 'New world…', icon: 'add', onSelect: () => setShowCreate(true) },
  ];

  const openCategory = (name: string) => {
    setActiveCategory(name);
    setView('category');
  };

  const deleteSelectedWorld = async () => {
    if (!selectedWorld || selectedWorld.id === EARTH_WORLD_ID) return;
    try {
      const impact = await api.worldDeletionImpact(selectedWorld.id);
      const references = impact.note_references + impact.category_references + impact.lookup_references;
      if (references > 0) {
        setError(`Cannot delete ${selectedWorld.display_name}: ${references} saved location reference(s) still use it.`);
        return;
      }
      const confirmed = await requestConfirmation({
        message: `Delete world “${selectedWorld.display_name}”? The image object will be kept.`,
        confirmLabel: 'Delete world',
        destructive: true,
      });
      if (!confirmed) return;
      await api.deleteWorld(selectedWorld.id);
      setActiveWorld(EARTH_WORLD_ID);
      await reloadWorlds(EARTH_WORLD_ID);
    } catch (caught) {
      setError(String(caught));
    }
  };

  return (
    <div className="wv-root">
      <PageHeader
        title="Worlds"
        secondary={
          <div className="wv-action-row">
            <OverflowMenu
              className="wv-world-picker-menu"
              items={worldPickerItems}
              align="start"
              triggerClassName="btn wv-world-picker"
              triggerAriaLabel={`World: ${selectedWorld?.display_name ?? 'none'}. Choose a world`}
              menuAriaLabel="Worlds"
              triggerContent={(
                <>
                  <Icon name={selectedWorld?.kind === 'image' ? 'map' : 'public'} size={18} />
                  <span className="wv-world-picker-name">{selectedWorld?.display_name ?? 'Worlds'}</span>
                  <Icon name="expand_more" size={18} />
                </>
              )}
            />
            <button
              type="button"
              className="btn btn--ghost wv-grid-toggle"
              aria-pressed={showGrid}
              onClick={toggleGrid}
            >
              <Icon name="grid_on" size={18} /> Grid
            </button>
            <button
              type="button"
              className="btn btn--ghost wv-text-action wv-new-world-action"
              onClick={() => setShowCreate(true)}
            >
              <Icon name="add" size={18} /> New world
            </button>
            {selectedWorld && selectedWorld.id !== EARTH_WORLD_ID && (
              <OverflowMenu
                items={[{
                  key: 'delete-world',
                  label: 'Delete world…',
                  icon: 'delete',
                  danger: true,
                  onSelect: () => { void deleteSelectedWorld(); },
                }]}
                className="wv-manage-menu"
                triggerClassName="btn btn--ghost btn--icon"
                triggerAriaLabel={`Manage ${selectedWorld.display_name}`}
                menuAriaLabel={`Manage ${selectedWorld.display_name}`}
              />
            )}
          </div>
        }
      />

      {error && <div className="wv-error-banner" onClick={() => setError(null)}>{error}</div>}
      {overlay ? (
        <WorldStage
          // Keyed by world so a temporary pin (and its coordinate token) never carries over
          // onto a different world's map.
          key={overlay.world.id}
          overlay={overlay}
          backdrop={backdrop}
          showGrid={showGrid}
          onOpenNote={openEditor}
          onOpenCategory={openCategory}
        />
      ) : (
        <div className="wv-state">Loading world…</div>
      )}

      {showCreate && (
        <CreateWorldDialog
          onCancel={() => setShowCreate(false)}
          onCreated={async (world) => {
            setShowCreate(false);
            await reloadWorlds(world.id);
          }}
        />
      )}
    </div>
  );
}

function CreateWorldDialog({ onCancel, onCreated }: {
  onCancel: () => void;
  onCreated: (world: World) => Promise<void>;
}) {
  const displayNameInputRef = useRef<HTMLInputElement>(null);
  const [displayName, setDisplayName] = useState('');
  const [images, setImages] = useState<NoteDto[]>([]);
  const [selectedAssetUuid, setSelectedAssetUuid] = useState('');
  const [preview, setPreview] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const reloadImages = useCallback(async () => {
    const notes = await api.listNotes();
    setImages(notes.filter((note) => (note.type === 'picture' || note.type === 'drawing') && note.asset));
  }, []);

  useEffect(() => {
    // Initial asynchronous load for the dialog.
    reloadImages().catch((caught) => setError(String(caught)));
  }, [reloadImages]);

  const selectedImage = useMemo(
    () => images.find((image) => image.asset?.uuid === selectedAssetUuid),
    [images, selectedAssetUuid],
  );

  useEffect(() => {
    // Avoid showing the previously selected asset while the next preview loads.
    setPreview(null);
    if (!selectedAssetUuid) return;
    api.assetData(selectedAssetUuid).then(setPreview).catch((caught) => setError(String(caught)));
  }, [selectedAssetUuid]);

  // An imported image is already a note; only the typed name and the picked backdrop would be lost.
  const closeUnlessEdited = useDiscardGuardedClose({
    hasUnsavedInput: displayName.trim() !== '' || selectedAssetUuid !== '',
    onClose: onCancel,
    discardMessage: DISCARD_NEW_WORLD_MESSAGE,
  });

  const importImage = async () => {
    const selected = await openDialog({ multiple: false, title: 'Choose world backdrop', filters: IMAGE_FILTER });
    if (!selected || typeof selected !== 'string') return;
    setBusy(true);
    try {
      const note = await api.importImageObject(selected);
      await reloadImages();
      setSelectedAssetUuid(note.asset?.uuid ?? '');
      if (!displayName.trim()) setDisplayName(note.title);
    } catch (caught) {
      setError(String(caught));
    } finally {
      setBusy(false);
    }
  };

  const create = async () => {
    if (!displayName.trim() || !selectedAssetUuid) return;
    setBusy(true);
    try {
      const world = await api.createImageWorld({
        display_name: displayName.trim(),
        backdrop_asset_uuid: selectedAssetUuid,
      });
      await onCreated(world);
    } catch (caught) {
      setError(String(caught));
      setBusy(false);
    }
  };

  return (
    <Dialog
      open
      onClose={closeUnlessEdited}
      dismissible={!busy}
      title="Create image world"
      className="wv-dialog"
      initialFocusRef={displayNameInputRef}
      actions={<>
        <button className="btn" onClick={closeUnlessEdited} disabled={busy}>Cancel</button>
        <button className="btn btn--primary" onClick={create} disabled={busy || !displayName.trim() || !selectedAssetUuid}>
          {busy ? 'Working…' : 'Create world'}
        </button>
      </>}
    >
      {error && <div className="wv-error-banner" role="alert">{error}</div>}
      <label>
        Display name
        <input ref={displayNameInputRef} value={displayName} onChange={(event) => setDisplayName(event.target.value)} />
      </label>
      <label>
        Backdrop image
        <select value={selectedAssetUuid} onChange={(event) => setSelectedAssetUuid(event.target.value)}>
          <option value="">Choose a Picture or Drawing…</option>
          {images.map((image) => (
            <option key={image.id} value={image.asset?.uuid}>{image.title || image.asset?.original_filename}</option>
          ))}
        </select>
      </label>
      <button className="btn wv-import-button" onClick={importImage} disabled={busy}>
        Import a new image…
      </button>
      {selectedImage?.asset && (
        <div className="wv-create-preview">
          {preview && <img src={preview} alt="" loading="lazy" decoding="async" />}
          <span>{selectedImage.asset.intrinsic_dimensions[0]} × {selectedImage.asset.intrinsic_dimensions[1]}</span>
        </div>
      )}
    </Dialog>
  );
}
