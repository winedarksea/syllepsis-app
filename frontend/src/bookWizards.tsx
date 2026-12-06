// Book-creation wizards shown from the BookPicker (new empty book, book from an exported pack)
// and the modal shell every picker dialog uses.

import { useCallback, useState } from 'react';
import type { FormEvent, ReactNode } from 'react';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { api } from './lib/api';
import type { BookInfo } from './types';

const PACK_FILTER = [{ name: 'Syllepsis pack', extensions: ['synpack.json', 'json'] }];

export interface BookWizardProps {
  onCancel: () => void;
  onCreated: (info: BookInfo) => Promise<void>;
  onError: (message: string) => void;
}

export function CreateBookWizard({ onCancel, onCreated, onError }: BookWizardProps) {
  const [name, setName] = useState('');
  const [language, setLanguage] = useState('en');
  const [location, setLocation] = useState('');
  const [parentPath, setParentPath] = useState('');
  const [busy, setBusy] = useState(false);

  const chooseParent = useCallback(async () => {
    const selected = await openDialog({
      directory: true,
      multiple: false,
      title: 'Choose where to create the new book folder',
    });
    if (selected && typeof selected === 'string') setParentPath(selected);
  }, []);

  const submit = useCallback(async (event: FormEvent) => {
    event.preventDefault();
    if (!name.trim() || !parentPath) return;
    setBusy(true);
    try {
      const info = await api.createBookInParent(
        parentPath,
        name.trim(),
        language.trim() || undefined,
        location.trim() || undefined,
      );
      await onCreated(info);
    } catch (error) {
      onError(String(error));
      setBusy(false);
    }
  }, [language, location, name, onCreated, onError, parentPath]);

  return (
    <WizardShell title="Create New Book" onCancel={onCancel}>
      <form className="wizard-form" onSubmit={submit}>
        <label className="wizard-field">
          <span>Book name</span>
          <input value={name} onChange={(event) => setName(event.target.value)} autoFocus />
        </label>
        <label className="wizard-field">
          <span>Primary language</span>
          <input value={language} onChange={(event) => setLanguage(event.target.value)} />
        </label>
        <label className="wizard-field">
          <span>Default location (optional)</span>
          <input
            value={location}
            onChange={(event) => setLocation(event.target.value)}
            placeholder={'e.g. "London" or "51.5,-0.13"'}
          />
          <span className="wizard-hint">
            A place name or coordinates used to pin notes on a map — not where the book is saved.
          </span>
        </label>
        <label className="wizard-field">
          <span>Parent folder</span>
          <div className="path-picker">
            <input value={parentPath} readOnly placeholder="Choose a folder" />
            <button type="button" className="picker-btn picker-btn-secondary" onClick={chooseParent}>
              Choose...
            </button>
          </div>
        </label>
        <div className="wizard-actions">
          <button type="button" className="picker-btn picker-btn-secondary" onClick={onCancel}>
            Cancel
          </button>
          <button type="submit" className="picker-btn picker-btn-primary" disabled={busy || !name.trim() || !parentPath}>
            Create Book
          </button>
        </div>
      </form>
    </WizardShell>
  );
}

export function ImportBookWizard({ onCancel, onCreated, onError }: BookWizardProps) {
  const [packPath, setPackPath] = useState('');
  const [parentPath, setParentPath] = useState('');
  const [bookName, setBookName] = useState('');
  const [busy, setBusy] = useState(false);

  const choosePack = useCallback(async () => {
    const selected = await openDialog({
      multiple: false,
      title: 'Choose exported book pack',
      filters: PACK_FILTER,
    });
    if (!selected || typeof selected !== 'string') return;
    setBusy(true);
    try {
      const manifest = await api.readPackManifest(selected);
      setPackPath(selected);
      setBookName((currentName) => currentName.trim() || manifest.name);
    } catch (error) {
      onError(String(error));
    } finally {
      setBusy(false);
    }
  }, [onError]);

  const chooseParent = useCallback(async () => {
    const selected = await openDialog({
      directory: true,
      multiple: false,
      title: 'Choose where to create the imported book folder',
    });
    if (selected && typeof selected === 'string') setParentPath(selected);
  }, []);

  const submit = useCallback(async (event: FormEvent) => {
    event.preventDefault();
    if (!packPath || !parentPath || !bookName.trim()) return;
    setBusy(true);
    try {
      const info = await api.importPackAsBook(packPath, parentPath, bookName.trim());
      await onCreated(info);
    } catch (error) {
      onError(String(error));
      setBusy(false);
    }
  }, [bookName, onCreated, onError, packPath, parentPath]);

  return (
    <WizardShell title="Import Book" onCancel={onCancel}>
      <form className="wizard-form" onSubmit={submit}>
        <label className="wizard-field">
          <span>Pack file</span>
          <div className="path-picker">
            <input value={packPath} readOnly placeholder="Choose a .synpack.json file" />
            <button type="button" className="picker-btn picker-btn-secondary" onClick={choosePack}>
              Choose...
            </button>
          </div>
        </label>
        <label className="wizard-field">
          <span>Book name</span>
          <input value={bookName} onChange={(event) => setBookName(event.target.value)} />
        </label>
        <label className="wizard-field">
          <span>Parent folder</span>
          <div className="path-picker">
            <input value={parentPath} readOnly placeholder="Choose a folder" />
            <button type="button" className="picker-btn picker-btn-secondary" onClick={chooseParent}>
              Choose...
            </button>
          </div>
        </label>
        <div className="wizard-actions">
          <button type="button" className="picker-btn picker-btn-secondary" onClick={onCancel}>
            Cancel
          </button>
          <button type="submit" className="picker-btn picker-btn-primary" disabled={busy || !packPath || !parentPath || !bookName.trim()}>
            Import Book
          </button>
        </div>
      </form>
    </WizardShell>
  );
}

export function WizardShell({ title, onCancel, children }: { title: string; onCancel: () => void; children: ReactNode }) {
  return (
    <div className="wizard-backdrop" role="presentation">
      <section className="wizard-panel" role="dialog" aria-modal="true" aria-labelledby="wizard-title">
        <div className="wizard-header">
          <h2 id="wizard-title">{title}</h2>
          <button className="wizard-close" onClick={onCancel} aria-label="Close">
            x
          </button>
        </div>
        {children}
      </section>
    </div>
  );
}
