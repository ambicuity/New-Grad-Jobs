// @vitest-environment jsdom
import { cleanup, render, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { SponsorMarquee } from './SponsorMarquee.jsx';
import { SITE_SPONSORS } from '../../data/sponsors.js';

afterEach(cleanup);

describe('SponsorMarquee', () => {
  it('shows each website sponsor once to assistive tech, with its logo and link', () => {
    render(<SponsorMarquee sponsors={SITE_SPONSORS} />);
    const region = screen.getByRole('region', { name: 'Website sponsors' });
    for (const s of SITE_SPONSORS) {
      const links = within(region).getAllByRole('link', { name: new RegExp(`${s.name}.*sponsor`, 'i') });
      expect(links).toHaveLength(1);
      expect(links[0].getAttribute('href')).toBe(s.url);
      expect(links[0].getAttribute('rel')).toContain('sponsored');
      expect(links[0].querySelector('img').getAttribute('src')).toBe(s.logo);
    }
    expect(within(region).getAllByRole('link', { name: /become a sponsor/i })).toHaveLength(1);
    expect(region.textContent).not.toMatch(/\$\d+\s*\/mo/i);
  });

  it('hides the repeated copies that make the strip loop from screen readers and the tab order', () => {
    const { container } = render(<SponsorMarquee sponsors={SITE_SPONSORS} />);
    const copies = container.querySelectorAll('[data-marquee-copy]');
    expect(copies.length).toBeGreaterThan(1);
    for (const copy of [...copies].slice(1)) {
      expect(copy.getAttribute('aria-hidden')).toBe('true');
      for (const a of copy.querySelectorAll('a')) expect(a.getAttribute('tabindex')).toBe('-1');
    }
  });

  it('only lists sponsors whose tier includes the website', () => {
    expect(SITE_SPONSORS.every((s) => s.placements.includes('site'))).toBe(true);
    expect(SITE_SPONSORS.every((s) => s.logo && s.tagline)).toBe(true);
  });

  it('renders only the call to action when there are no website sponsors', () => {
    render(<SponsorMarquee sponsors={[]} />);
    const region = screen.getByRole('region', { name: 'Website sponsors' });
    expect(within(region).getAllByRole('link')).toHaveLength(1);
  });
});

describe('website sponsor logos', () => {
  it('are served from public/ so the board CSP (same-origin images) allows them', async () => {
    const { existsSync, readFileSync } = await import('node:fs');
    const { resolve } = await import('node:path');
    for (const s of SITE_SPONSORS) {
      expect(s.logo).toMatch(/^\.\/assets\/[a-z0-9-]+\.(svg|png|webp)$/);
      const file = resolve(__dirname, '../../../public', s.logo);
      expect(existsSync(file), `${s.name} logo missing: ${s.logo}`).toBe(true);
      if (s.logo.endsWith('.svg')) {
        const svg = readFileSync(file, 'utf8');
        // An SVG drawn as <img> cannot run scripts, but it must not pull anything from another origin either.
        expect(svg).not.toMatch(/<script/i);
        expect(svg).not.toMatch(/(href|src)="https?:/i);
      }
    }
  });

  it('includes Utilio with its own link', () => {
    const utilio = SITE_SPONSORS.find((s) => s.name === 'Utilio');
    expect(utilio).toBeTruthy();
    expect(utilio.url).toBe('https://utilio.riteshrana.engineer/');
  });

  it('includes ExpertEdge with its campaign link and its own mark', () => {
    const expertEdge = SITE_SPONSORS.find((s) => s.name === 'ExpertEdge');
    expect(expertEdge).toBeTruthy();
    expect(expertEdge.url).toBe(
      'https://www.expertedge.org/roles/devops-engineer?utm_source=riteshrana&utm_medium=newsletter&utm_campaign=team-partner',
    );
    expect(expertEdge.logo).toBe('./assets/expertedge-mark.svg');
  });

  it('logoOnly (phones): shows just each logo, keeps the name for screen readers and as a tooltip', () => {
    render(<SponsorMarquee sponsors={SITE_SPONSORS} logoOnly />);
    const region = screen.getByRole('region', { name: 'Website sponsors' });
    for (const s of SITE_SPONSORS) {
      const link = within(region).getByRole('link', { name: new RegExp(`${s.name}.*sponsor`, 'i') });
      expect(link.querySelector('img').getAttribute('src')).toBe(s.logo);
      expect(link.getAttribute('title')).toBe(s.name);
      expect(link.textContent).toBe('');
    }
    expect(region.textContent).not.toContain(SITE_SPONSORS[0].tagline);
    expect(within(region).getByRole('link', { name: /become a sponsor/i }).textContent).toContain('YOUR LOGO HERE');
  });
});
