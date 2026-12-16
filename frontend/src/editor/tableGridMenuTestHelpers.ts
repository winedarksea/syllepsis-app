// Opens the table toolbar's menus in tests and picks from them.

import { fireEvent, screen, within } from '@testing-library/react';

type TableMenu = 'Table' | 'Row' | 'Column';

/** Opens one of the toolbar's menus and returns an item, whose label may end in the name it acts on. */
export function tableMenuItem(menu: TableMenu, label: string | RegExp, toolbar: HTMLElement = document.body): HTMLButtonElement {
  if (!screen.queryByRole('menu', { name: `${menu} actions` })) {
    fireEvent.click(within(toolbar).getByRole('button', { name: menu }));
  }
  return within(screen.getByRole('menu', { name: `${menu} actions` })).getByRole('menuitem', { name: label }) as HTMLButtonElement;
}

export function chooseTableMenuItem(menu: TableMenu, label: string | RegExp, toolbar?: HTMLElement): void {
  fireEvent.click(tableMenuItem(menu, label, toolbar));
}
