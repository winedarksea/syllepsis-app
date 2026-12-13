import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { NewNoteMenu } from './NewNoteMenu';

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

function renderNewNoteMenu(placement: 'sidebar' | 'header') {
  const handlers = { onCreateNote: vi.fn(), onNewDrawing: vi.fn(), onImportImage: vi.fn() };
  render(<NewNoteMenu placement={placement} {...handlers} />);
  return handlers;
}

describe('NewNoteMenu', () => {
  it('creates a plain note from the primary button, as the sidebar and Notebox header both do', () => {
    const { onCreateNote } = renderNewNoteMenu('header');
    fireEvent.click(screen.getByRole('button', { name: 'New note' }));
    expect(onCreateNote).toHaveBeenCalledWith('note', 'note');
  });

  it('offers the other types, a drawing and a picture from one menu', () => {
    const { onCreateNote, onNewDrawing, onImportImage } = renderNewNoteMenu('header');
    fireEvent.click(screen.getByRole('button', { name: 'Create another type' }));
    fireEvent.click(screen.getByRole('menuitem', { name: /New to-do/ }));
    expect(onCreateNote).toHaveBeenCalledWith('note', 'todo');

    fireEvent.click(screen.getByRole('button', { name: 'Create another type' }));
    fireEvent.click(screen.getByRole('menuitem', { name: /New table/ }));
    expect(onCreateNote).toHaveBeenLastCalledWith('table', undefined);

    fireEvent.click(screen.getByRole('button', { name: 'Create another type' }));
    fireEvent.click(screen.getByRole('menuitem', { name: /New drawing/ }));
    fireEvent.click(screen.getByRole('button', { name: 'Create another type' }));
    fireEvent.click(screen.getByRole('menuitem', { name: /Import image/ }));
    expect(onNewDrawing).toHaveBeenCalledTimes(1);
    expect(onImportImage).toHaveBeenCalledTimes(1);
  });

  it('marks its placement so the sidebar menu can open upward', () => {
    renderNewNoteMenu('sidebar');
    expect(document.querySelector('.new-note-menu--sidebar')).not.toBeNull();
  });
});
