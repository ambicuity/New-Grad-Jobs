import { useState } from 'react';
import { BBG, REPO_URL } from '../../lib/theme.js';
import { useIsMobile } from '../../hooks/useIsMobile.js';

const LINKS = [
  { href: REPO_URL, label: 'Repo', ext: true },
  { href: `${REPO_URL}/blob/main/README.md`, label: 'README', ext: true },
  { href: `${REPO_URL}/issues`, label: 'Issues', ext: true },
  { href: './jobs/', label: 'Browse', ext: false, title: 'Jobs by role, company, city and work setup' },
  { href: './guides/', label: 'Guides', ext: false, title: 'New grad job search guides' },
  { href: './about/', label: 'About', ext: false, title: 'How this board works: sources, rules, this run' },
  { href: './jobs.json', label: 'API', ext: false, title: 'Public JSON feed of all jobs' },
  { href: './feed.xml', label: 'RSS', ext: false },
  { href: `${REPO_URL}/actions/workflows/update-jobs.yml`, label: 'Status', ext: true, title: 'Scraper workflow runs' },
  { href: './sponsor/', label: 'Sponsor', ext: false, title: 'Sponsor the board: audience reach, tiers and contact' },
];
// Policy pages, built from site/content/legal/*.md (scripts/seo/legal.mjs).
const LEGAL = [
  { href: './terms/', label: 'Terms', ext: false, title: 'Terms of Service' },
  { href: './privacy/', label: 'Privacy', ext: false, title: 'Privacy Policy' },
  { href: './copyright/', label: 'Copyright', ext: false, title: 'Copyright, attribution and third-party content' },
  { href: './data-sources/', label: 'Data sources', ext: false, title: 'Where every listing comes from' },
];
const SOCIALS = [
  { href: 'https://github.com/ambicuity', label: 'GH', title: 'Ritesh Rana on GitHub' },
  { href: 'https://buymeacoffee.com/ritesh.rana', label: 'BMC', title: 'Buy Me a Coffee' },
];
// 24px line box: WCAG 2.2 minimum target size (2.5.8) for the footer links.
const linkStyle = { color: BBG.dim, textDecoration: 'none', borderBottom: `1px dotted ${BBG.rule2}`, display: 'inline-block', lineHeight: '22px', minHeight: 24, minWidth: 24, textAlign: 'center' };

// Phones: the most-used links in one row and a MORE button for the rest, so the
// footer does not take a third of a small screen from the job list (it was 173px
// of 568px on an iPhone SE). Every link is still one tap away.
const QUICK_LINKS = Object.freeze(['Guides', 'Sponsor', 'Privacy']);
const ALL_LINKS = [...LINKS, ...LEGAL];
const QUICK = Object.freeze(QUICK_LINKS.map((label) => ALL_LINKS.find((it) => it.label === label)));

const moreButtonStyle = {
  background: 'transparent', border: `1px solid ${BBG.rule2}`, color: BBG.ink, fontFamily: 'inherit',
  fontSize: 11, letterSpacing: 0.5, padding: '0 10px', minHeight: 32, cursor: 'pointer',
};

// Bottom-right footer: nav links / socials / version+copyright, right-aligned
// in a thin row beneath the tab-level status bar.
export function SiteFooter() {
  const isMobile = useIsMobile();
  const [expanded, setExpanded] = useState(false);
  const compact = isMobile && !expanded;
  return (
    <footer style={{
      display: 'flex', justifyContent: isMobile ? 'center' : 'flex-end',
      borderTop: `1px solid ${BBG.rule2}`, background: BBG.panel,
      padding: isMobile ? '4px 10px' : '0 14px', gap: isMobile ? 10 : 14,
      fontSize: 11, color: BBG.dim, letterSpacing: 0.3, flexWrap: 'wrap', alignItems: 'center',
    }}>
      {compact ? <FooterRow items={QUICK} /> : (
        <>
          <FooterRow items={LINKS} />
          <FooterRow items={LEGAL} label="Legal" />
          <FooterRow items={SOCIALS} />
          <span>
            <span title="Continuously deployed from main">rolling · main</span>
            {' · '}Made with <span aria-hidden="true">♥️</span>
            {' · '}© 2026–2027{' '}
            <a href="https://github.com/ambicuity" target="_blank" rel="noopener noreferrer" style={linkStyle}>
              ambicuity
            </a>
          </span>
        </>
      )}
      {isMobile && (
        <button type="button" aria-expanded={expanded} onClick={() => setExpanded((v) => !v)} style={moreButtonStyle}>
          {expanded ? 'LESS ▴' : 'MORE ▾'}
        </button>
      )}
    </footer>
  );
}

function FooterRow({ items, label }) {
  const Row = label ? 'nav' : 'span';
  return (
    <Row aria-label={label} style={label ? { display: 'inline' } : undefined}>
      {items.map((it, i) => (
        <span key={it.label}>
          <a
            href={it.href}
            target={it.ext === false ? undefined : '_blank'}
            rel={it.ext === false ? undefined : 'noopener noreferrer'}
            title={it.title || it.label}
            style={linkStyle}
            onMouseEnter={(e) => { e.currentTarget.style.color = BBG.acc; }}
            onMouseLeave={(e) => { e.currentTarget.style.color = BBG.dim; }}
          >
            {it.label}
          </a>
          {i < items.length - 1 ? ' · ' : ''}
        </span>
      ))}
    </Row>
  );
}
