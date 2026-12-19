// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { COUNTRY_FACET } from '../lib/location.js';
import { CountryDropdown } from './FilterDropdown.jsx';

afterEach(cleanup);

it.each([false, true])('every country is selectable with counts shown = %s', (showCounts) => {
  const counts = new Map(COUNTRY_FACET.map(([code]) => [code, 1]));
  const onToggle = vi.fn();
  render(<CountryDropdown counts={counts} selected={new Set()} onToggle={onToggle} showCounts={showCounts} />);
  fireEvent.click(screen.getByRole('button', { name: 'Toggle COUNTRY' }));
  const choices = screen.getAllByRole('button', { pressed: false });
  expect(choices.map((button) => button.textContent)).toEqual(
    COUNTRY_FACET.map(([, label]) => showCounts ? `${label} (1)` : label),
  );
  for (const button of choices) fireEvent.click(button);
  expect(onToggle.mock.calls).toEqual(COUNTRY_FACET.map(([code]) => [code]));
});
