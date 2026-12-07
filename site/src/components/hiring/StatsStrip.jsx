import { BBG } from '../../lib/theme.js';
import { Stat } from '../ui.jsx';
import { SITE_SPONSORS } from '../../data/sponsors.js';
import { SponsorMarquee } from './SponsorMarquee.jsx';

/**
 * Top strip of headline numbers for the whole feed (not the filtered view).
 * Every value comes from computeStats() — see lib/stats.js. After the numbers,
 * the moving strip of website sponsors (SponsorMarquee; on phones it is in StatusBar).
 * @param {{stats: import('../../lib/stats.js').FeedStats, isMobile: boolean}} props
 */
export function StatsStrip({ stats, isMobile }) {
  const { comp } = stats;
  return (
    <div
      role="region"
      aria-label="Feed statistics"
      // Scrolls sideways on phones, so keyboard users must be able to focus it (WCAG 2.1.1).
      tabIndex={isMobile ? 0 : undefined}
      style={{
        display: 'flex', alignItems: 'center', borderBottom: `1px solid ${BBG.rule2}`,
        padding: '10px 14px', gap: isMobile ? 14 : 18,
        // Phones can't fit every stat side-by-side; let them scroll horizontally
        // rather than wrap or shrink below legibility.
        overflowX: isMobile ? 'auto' : 'visible',
      }}
    >
      <Stat
        label="OPEN"
        value={stats.open}
        delta={`${stats.companies} companies${stats.closed ? ` · ${stats.closed} closed` : ''}`}
      />
      <Stat label="NEW 24H" value={stats.newToday} delta="posted <24h ago" deltaC={BBG.ok} />
      <Stat
        label="MED COMP"
        value={comp.median === null ? '—' : `$${comp.median}k`}
        delta={comp.n ? `midpoint of ${comp.n} US-dollar ranges` : 'no US-dollar ranges posted'}
      />
      <Stat label="VISA" value={stats.visaClear.pct} delta="no restriction stated" />
      {/* Website sponsors (README + Website tier) fill the rest of the row on wide screens. Phones show
          them in the bottom status bar instead (StatusBar), where they are not hidden off-screen in this scroller. */}
      {!isMobile && (
        <div style={{ flex: 1, minWidth: 0 }}>
          <SponsorMarquee sponsors={SITE_SPONSORS} />
        </div>
      )}
    </div>
  );
}
