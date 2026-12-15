// What the New note menu (sidebar footer, Notebox header), a category's New and Cmd/Ctrl+N do: create a note of a
// type, a drawing, or a picture note, then open it with the caret in the body. Failures show as an
// error toast; createNoteAndOpenEditor already folds duplicate clicks into one creation.

import { open as openFileDialog } from '@tauri-apps/plugin-dialog';
import type { ClassificationKind, ObjectType } from '../types';
import {
  createDrawingAndOpenEditor, createNoteAndOpenEditor, importImageAndOpenEditor,
} from './createNoteAndOpenEditor';
import { showErrorToast } from './toastStore';

const IMPORTABLE_IMAGE_EXTENSIONS = ['png', 'jpg', 'jpeg', 'gif', 'webp', 'svg'];

export function createNewNoteOfType(type: ObjectType = 'note', classification?: ClassificationKind): void {
  createNoteAndOpenEditor(type, { classification })
    .catch((error) => showErrorToast(error, 'Could not create the note'));
}

/** A category page's "New in …". */
export function createNewNoteInCategory(category: string): void {
  createNoteAndOpenEditor('note', { category })
    .catch((error) => showErrorToast(error, 'Could not create the note'));
}

export function createNewDrawing(): void {
  createDrawingAndOpenEditor().catch((error) => showErrorToast(error, 'Could not create the drawing'));
}

// A second click while the picker is up must not open another picker.
let imagePickerOpen = false;

export async function importImageAsNewNote(): Promise<void> {
  if (imagePickerOpen) return;
  imagePickerOpen = true;
  try {
    const selected = await openFileDialog({
      multiple: false,
      title: 'Import Picture or Drawing',
      filters: [{ name: 'Images', extensions: IMPORTABLE_IMAGE_EXTENSIONS }],
    });
    // Released before the import: the picker is closed, and a slow import must not block another pick.
    imagePickerOpen = false;
    if (!selected || typeof selected !== 'string') return;
    await importImageAndOpenEditor(selected);
  } catch (error) {
    showErrorToast(error, 'Could not import the image');
  } finally {
    imagePickerOpen = false;
  }
}
