import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { PreviewItemCard } from './PreviewItemCard';
import { previewItem } from './textImportTestFixtures';

vi.mock('../../components/Icon', () => ({
  Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span>,
}));

afterEach(cleanup);

describe('PreviewItemCard', () => {
  it('names the join to the previous note in words, not the raw prior kind', () => {
    const item = {
      ...previewItem(0, 'Alpha'),
      intended_prior: { target: 'category' as const, target_label: 'journal', kind: 'new_paragraph' as const },
      accepted: true,
      preview_item_key: '1:0',
    };
    render(
      <PreviewItemCard
        item={item}
        displayNumber={1}
        compact={false}
        duplicateMatches={[]}
        confirmLeavePreview={async () => true}
        onChange={vi.fn()}
        onRemove={vi.fn()}
      />,
    );
    expect(screen.getByText('New paragraph')).toBeTruthy();
    expect(screen.queryByText('new_paragraph')).toBeNull();
  });
});
