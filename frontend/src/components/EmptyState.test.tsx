import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { EmptyState } from './EmptyState';

afterEach(cleanup);

describe('EmptyState', () => {
  it('renders the title and description', () => {
    render(<EmptyState title="All caught up" description="Every note has a place in the book." />);
    expect(screen.getByText('All caught up')).toBeTruthy();
    expect(screen.getByText('Every note has a place in the book.')).toBeTruthy();
  });

  it('calls the action when its button is clicked', () => {
    const onClick = vi.fn();
    render(<EmptyState title="Write your first note" action={{ label: 'New Note', icon: 'add', onClick }} />);
    const button = screen.getByRole('button', { name: /New Note/ });
    expect(button.className).toContain('btn--primary');
    fireEvent.click(button);
    expect(onClick).toHaveBeenCalledTimes(1);
  });

  it('uses a plain button when the action is not primary', () => {
    render(<EmptyState title="No notes match" action={{ label: 'Reset filters', onClick: () => {}, primary: false }} />);
    expect(screen.getByRole('button', { name: 'Reset filters' }).className).not.toContain('btn--primary');
  });

  it('renders no button without an action', () => {
    render(<EmptyState title="Trash is empty" />);
    expect(screen.queryByRole('button')).toBeNull();
  });

  it('renders the title as a heading only when a level is given', () => {
    const { rerender } = render(<EmptyState title="Your book starts here" />);
    expect(screen.queryByRole('heading')).toBeNull();
    rerender(<EmptyState title="Your book starts here" headingLevel={2} />);
    expect(screen.getByRole('heading', { level: 2, name: 'Your book starts here' })).toBeTruthy();
  });

  it('disables the action with its reason as the tooltip, or while it runs', () => {
    const onClick = vi.fn();
    const { rerender } = render(
      <EmptyState title="No commentary yet" action={{ label: 'Run fact-check', onClick, disabledReason: 'Unlock first' }} />,
    );
    const button = screen.getByRole('button', { name: 'Run fact-check' }) as HTMLButtonElement;
    expect(button.disabled).toBe(true);
    expect(button.title).toBe('Unlock first');
    fireEvent.click(button);
    expect(onClick).not.toHaveBeenCalled();

    rerender(<EmptyState title="No commentary yet" action={{ label: 'Queueing…', onClick, busy: true }} />);
    expect((screen.getByRole('button', { name: 'Queueing…' }) as HTMLButtonElement).disabled).toBe(true);
  });
});
