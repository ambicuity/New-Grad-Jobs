import { BBG } from '../../lib/theme.js';
import { SPONSOR_TIERS } from '../../data/sponsors.js';

// A slowly moving strip of the website sponsors (README + Website tier), with
// a "your logo here" slot that opens /sponsor/. The strip is the item list
// repeated until it is wide enough to loop; only the first copy is exposed to
// screen readers and the tab order. It stops on hover or keyboard focus, and
// stands still for people who ask for reduced motion.

const SECONDS_PER_ITEM = 9;
const SECONDS_PER_LOGO = 4; // logo-only items are short; keep the same calm pace across the screen
const COPIES = 4; // two halves of two lists each: translating by -50% loops seamlessly
const SITE_TIER = SPONSOR_TIERS.find((t) => t.id === 'readme-site');

const MARQUEE_CSS = `
@keyframes ngj-marquee { from { transform: translateX(0); } to { transform: translateX(-50%); } }
.ngj-marquee-track { animation: ngj-marquee var(--ngj-marquee-duration) linear infinite; }
.ngj-marquee:hover .ngj-marquee-track, .ngj-marquee:focus-within .ngj-marquee-track { animation-play-state: paused; }
@media (prefers-reduced-motion: reduce) { .ngj-marquee-track { animation: none; } }
`;

const itemStyle = {
  display: 'inline-flex', alignItems: 'center', gap: 8, minHeight: 24,
  padding: '0 18px', textDecoration: 'none', whiteSpace: 'nowrap',
  borderRight: `1px solid ${BBG.rule2}`,
};

/** One sponsor: logo, name and tagline; with `logoOnly` (phones) just the logo, the name kept as its label and tooltip. */
function SponsorItem({ sponsor, hidden, logoOnly }) {
  const size = logoOnly ? 24 : 20;
  return (
    <a
      href={sponsor.url}
      target="_blank"
      rel="noopener noreferrer sponsored"
      tabIndex={hidden ? -1 : undefined}
      aria-label={`${sponsor.name}, website sponsor (opens in a new tab)`}
      title={logoOnly ? sponsor.name : undefined}
      style={logoOnly ? { ...itemStyle, padding: '0 14px', minWidth: 44, minHeight: 32, justifyContent: 'center' } : itemStyle}
    >
      <img src={sponsor.logo} alt="" width={size} height={size} style={{ display: 'block', borderRadius: 4 }} />
      {!logoOnly && <span style={{ color: BBG.ink, fontWeight: 600, fontSize: 12 }}>{sponsor.name}</span>}
      {!logoOnly && <span style={{ color: BBG.dim, fontSize: 11 }}>{sponsor.tagline}</span>}
    </a>
  );
}

function CallToAction({ hidden, logoOnly }) {
  return (
    <a
      href="./sponsor/"
      tabIndex={hidden ? -1 : undefined}
      aria-label="Become a sponsor: your logo here"
      style={{ ...itemStyle, color: BBG.acc, fontSize: 11, letterSpacing: 0.5 }}
    >
      <span aria-hidden="true" style={{
        width: 20, height: 20, border: `1px dashed ${BBG.acc}`, display: 'inline-flex',
        alignItems: 'center', justifyContent: 'center', fontSize: 12,
      }}>+</span>
      <span>YOUR LOGO HERE{SITE_TIER && !logoOnly ? ` · $${SITE_TIER.monthlyUsd}/MO` : ''} →</span>
    </a>
  );
}

function Copy({ sponsors, hidden, logoOnly }) {
  return (
    <div data-marquee-copy="" aria-hidden={hidden ? 'true' : undefined} style={{ display: 'flex', flexShrink: 0 }}>
      {sponsors.map((s) => <SponsorItem key={s.name} sponsor={s} hidden={hidden} logoOnly={logoOnly} />)}
      <CallToAction hidden={hidden} logoOnly={logoOnly} />
    </div>
  );
}

/** @param {{ sponsors: readonly { name: string, url: string, logo: string, tagline: string }[], width?: number|string, logoOnly?: boolean }} props */
export function SponsorMarquee({ sponsors, width = '100%', logoOnly = false }) {
  if (!sponsors.length) {
    return (
      <div role="region" aria-label="Website sponsors" style={{ display: 'flex', alignItems: 'center', minWidth: 0 }}>
        <CallToAction hidden={false} />
      </div>
    );
  }
  const duration = `${(sponsors.length + 1) * (logoOnly ? SECONDS_PER_LOGO : SECONDS_PER_ITEM)}s`;
  return (
    <div
      role="region"
      aria-label="Website sponsors"
      className="ngj-marquee"
      style={{
        display: 'flex', alignItems: 'center', gap: 10, minWidth: 0, width,
        borderLeft: `1px solid ${BBG.rule2}`, paddingLeft: 14,
      }}
    >
      <style>{MARQUEE_CSS}</style>
      <span style={{ fontSize: 11, color: BBG.dim, letterSpacing: 0.8, flexShrink: 0 }}>SPONSORS</span>
      <div style={{
        overflow: 'hidden', minWidth: 0, flex: 1,
        maskImage: 'linear-gradient(90deg, transparent, #000 24px, #000 calc(100% - 24px), transparent)',
        WebkitMaskImage: 'linear-gradient(90deg, transparent, #000 24px, #000 calc(100% - 24px), transparent)',
      }}>
        <div className="ngj-marquee-track" style={{ display: 'flex', width: 'max-content', '--ngj-marquee-duration': duration }}>
          {Array.from({ length: COPIES }, (_, i) => <Copy key={i} sponsors={sponsors} hidden={i > 0} logoOnly={logoOnly} />)}
        </div>
      </div>
    </div>
  );
}
