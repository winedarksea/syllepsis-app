import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { Dialog, type DialogProps } from './Dialog';
import { fakeVisualViewport } from '../test/fakeVisualViewport';

afterEach(cleanup);

function renderDialog(overrides: Partial<DialogProps> = {}) {
  const onClose = vi.fn();
  const view = render(
    <>
      <button type="button">Behind the dialog</button>
      <Dialog
        open
        onClose={onClose}
        title="Rename note"
        actions={<><button type="button">Cancel</button><button type="button">Save</button></>}
        {...overrides}
      >
        <input aria-label="New name" />
      </Dialog>
    </>,
  );
  return { ...view, onClose, panel: screen.queryByRole('dialog') as HTMLElement };
}

describe('Dialog', () => {
  it('portals into document.body and is labelled by its title', () => {
    const { panel, container } = renderDialog();
    expect(container.contains(panel)).toBe(false);
    expect(panel.closest('.dialog-backdrop')?.parentElement).toBe(document.body);
    expect(screen.getByRole('dialog', { name: 'Rename note' })).toBe(panel);
    expect(panel.getAttribute('aria-modal')).toBe('true');
  });

  it('renders nothing while closed', () => {
    renderDialog({ open: false });
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('closes on Escape and on a backdrop click', () => {
    const { panel, onClose } = renderDialog();
    fireEvent.keyDown(panel, { key: 'Escape' });
    expect(onClose).toHaveBeenCalledTimes(1);
    fireEvent.click(panel.parentElement!);
    expect(onClose).toHaveBeenCalledTimes(2);
  });

  it('ignores clicks inside the panel', () => {
    const { panel, onClose } = renderDialog();
    fireEvent.click(panel);
    fireEvent.click(screen.getByLabelText('New name'));
    expect(onClose).not.toHaveBeenCalled();
  });

  it('ignores Escape and backdrop clicks while not dismissible', () => {
    const { panel, onClose } = renderDialog({ dismissible: false });
    fireEvent.keyDown(panel, { key: 'Escape' });
    fireEvent.click(panel.parentElement!);
    expect(onClose).not.toHaveBeenCalled();
  });

  it('can keep Escape while ignoring backdrop clicks', () => {
    const { panel, onClose } = renderDialog({ closeOnBackdropClick: false });
    fireEvent.click(panel.parentElement!);
    expect(onClose).not.toHaveBeenCalled();
    fireEvent.keyDown(panel, { key: 'Escape' });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it('traps Tab focus inside the panel and makes the background inert', () => {
    const { panel } = renderDialog();
    const input = screen.getByLabelText('New name');
    const save = screen.getByRole('button', { name: 'Save' });
    expect(screen.getByText('Behind the dialog').closest('[inert]')).not.toBeNull();

    save.focus();
    fireEvent.keyDown(save, { key: 'Tab' });
    expect(document.activeElement).toBe(input);

    fireEvent.keyDown(input, { key: 'Tab', shiftKey: true });
    expect(document.activeElement).toBe(save);
    expect(panel.contains(document.activeElement)).toBe(true);
  });

  it('focuses initialFocusRef on open and restores focus on close', () => {
    const opener = document.createElement('button');
    document.body.appendChild(opener);
    opener.focus();
    const initialFocusRef = { current: null as HTMLInputElement | null };
    const onClose = vi.fn();
    const view = render(
      <Dialog open onClose={onClose} ariaLabel="Name" initialFocusRef={initialFocusRef}>
        <input ref={initialFocusRef} aria-label="Name field" />
      </Dialog>,
    );
    expect(document.activeElement).toBe(screen.getByLabelText('Name field'));
    view.rerender(<Dialog open={false} onClose={onClose} ariaLabel="Name" />);
    expect(document.activeElement).toBe(opener);
    opener.remove();
  });

  it('keeps keys typed in the dialog from reaching window shortcuts', () => {
    const windowKeyDowns: string[] = [];
    const record = (event: KeyboardEvent) => windowKeyDowns.push(event.key);
    window.addEventListener('keydown', record);
    try {
      renderDialog();
      fireEvent.keyDown(screen.getByLabelText('New name'), { key: 's', ctrlKey: true });
      expect(windowKeyDowns).toEqual([]);
    } finally {
      window.removeEventListener('keydown', record);
    }
  });

  it('submits as a form when onSubmit is given', () => {
    const onSubmit = vi.fn((event: { preventDefault: () => void }) => event.preventDefault());
    renderDialog({ onSubmit, actions: <button type="submit">Save</button> });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(onSubmit).toHaveBeenCalledTimes(1);
  });
});

describe('Dialog sheet and visual viewport', () => {
  let restoreViewport: (() => void) | null = null;
  afterEach(() => {
    restoreViewport?.();
    restoreViewport = null;
  });

  it('adds the sheet modifier to panel and backdrop only when asked', () => {
    const { panel, unmount } = renderDialog();
    expect(panel.classList.contains('dialog-panel--sheet')).toBe(false);
    unmount();
    const sheet = renderDialog({ sheet: true }).panel;
    expect(sheet.classList.contains('dialog-panel--sheet')).toBe(true);
    expect(sheet.parentElement?.classList.contains('dialog-backdrop--sheet')).toBe(true);
  });

  it('marks the backdrop while the soft keyboard is open and sizes it to the visible area', () => {
    const fake = fakeVisualViewport(601);
    restoreViewport = fake.restore;
    const { panel } = renderDialog({ sheet: true });
    const backdrop = panel.parentElement!;
    expect(backdrop.classList.contains('dialog-backdrop--keyboard-open')).toBe(false);
    fake.showKeyboard(280);
    expect(backdrop.classList.contains('dialog-backdrop--keyboard-open')).toBe(true);
    expect(document.documentElement.style.getPropertyValue('--visual-viewport-height')).toBe('321px');
    fake.hideKeyboard();
    expect(backdrop.classList.contains('dialog-backdrop--keyboard-open')).toBe(false);
  });
});
