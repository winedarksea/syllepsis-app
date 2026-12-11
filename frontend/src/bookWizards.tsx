// Book-creation wizards shown from the BookPicker (new empty book, book from an exported pack)
// and the modal shell every picker dialog uses.

import { useCallback, useRef, useState } from 'react';
import type { FormEvent, ReactNode, RefObject } from 'react';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { api } from './lib/api';
import { BookParentFolderField } from './BookParentFolderField';
import { Dialog } from './components/Dialog';
import { useDiscardGuardedClose } from './components/useDiscardGuardedClose';
import type { BookInfo } from './types';

const PACK_FILTER = [{ name: 'Syllepsis pack', extensions: ['synpack.json', 'json'] }];
const DEFAULT_BOOK_LANGUAGE = 'en';
const DISCARD_NEW_BOOK_MESSAGE = 'Discard the book details you entered?';

export interface BookWizardProps {
  onCancel: () => void;
  onCreated: (info: BookInfo) => Promise<void>;
  onError: (message: string) => void;
}

export function CreateBookWizard({ onCancel, onCreated, onError }: BookWizardProps) {
  const nameInputRef = useRef<HTMLInputElement>(null);
  const [name, setName] = useState('');
  const [language, setLanguage] = useState(DEFAULT_BOOK_LANGUAGE);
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

  const closeUnlessEdited = useDiscardGuardedClose({
    hasUnsavedInput: name.trim() !== '' || location.trim() !== '' || language !== DEFAULT_BOOK_LANGUAGE,
    onClose: onCancel,
    discardMessage: DISCARD_NEW_BOOK_MESSAGE,
  });

  return (
    <WizardShell title="Create New Book" onCancel={closeUnlessEdited} initialFocusRef={nameInputRef}>
      <form className="wizard-form" onSubmit={submit}>
        <label className="wizard-field">
          <span>Book name</span>
          <input ref={nameInputRef} value={name} onChange={(event) => setName(event.target.value)} />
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
        <BookParentFolderField
          parentPath={parentPath}
          setParentPath={setParentPath}
          onChooseParent={chooseParent}
          onError={onError}
        />
        <div className="wizard-actions">
          <button type="button" className="picker-btn picker-btn-secondary" onClick={closeUnlessEdited}>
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

  const closeUnlessEdited = useDiscardGuardedClose({
    hasUnsavedInput: packPath !== '' || bookName.trim() !== '',
    onClose: onCancel,
    discardMessage: DISCARD_NEW_BOOK_MESSAGE,
  });

  return (
    <WizardShell title="Import Book" onCancel={closeUnlessEdited}>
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
        <BookParentFolderField
          parentPath={parentPath}
          setParentPath={setParentPath}
          onChooseParent={chooseParent}
          onError={onError}
        />
        <div className="wizard-actions">
          <button type="button" className="picker-btn picker-btn-secondary" onClick={closeUnlessEdited}>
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

/** Modal shell for the picker's wizards and its Settings. Escape runs `onCancel`, which wizards
 * holding typed input route through useDiscardGuardedClose. No backdrop-click close: a stray tap
 * beside a half-filled form (or the Settings sheet) must not dismiss it. */
export function WizardShell({ title, onCancel, children, actions, className, initialFocusRef }: {
  title: string;
  onCancel: () => void;
  children: ReactNode;
  /** Pinned footer buttons, for shells whose content has no Cancel of its own (Settings). */
  actions?: ReactNode;
  /** Variant class on both the panel and the backdrop (e.g. `sv-launch` for Settings). */
  className?: string;
  initialFocusRef?: RefObject<HTMLElement | null>;
}) {
  return (
    <Dialog
      open
      onClose={onCancel}
      closeOnBackdropClick={false}
      title={title}
      className={['wizard-panel', className].filter(Boolean).join(' ')}
      backdropClassName={className}
      actions={actions}
      initialFocusRef={initialFocusRef}
    >
      {children}
    </Dialog>
  );
}
