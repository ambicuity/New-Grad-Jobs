import { Children, useId, useState } from 'react';
import { BBG } from '../lib/theme.js';
import { COUNTRY_FACET, countryQueryCode, matchesMetro } from '../lib/location.js';
import { Chip, ellipsis, sectionLabel, MIN_TARGET } from './ui.jsx';

export function FilterDropdown({ title, selected, children }) {
  const [expanded, setExpanded] = useState(false);
  const panelId = useId();
  const summary = selected.join(', ');
  return (
    <div role="group" aria-label={title} style={{ borderBottom: `1px solid ${BBG.rule}` }}>
      <button
        type="button"
        aria-label={`Toggle ${title}`}
        aria-expanded={expanded}
        aria-controls={panelId}
        aria-describedby={summary ? `${panelId}-summary` : undefined}
        onClick={() => setExpanded((value) => !value)}
        style={{
          ...sectionLabel, margin: 0, width: '100%', minHeight: 44, padding: '8px 12px',
          fontFamily: 'inherit', cursor: 'pointer', border: 0, textAlign: 'left',
          background: expanded ? BBG.panel2 : 'transparent', color: summary ? BBG.acc : BBG.ink,
        }}
      >
        <span style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 4 }}>
          {title}
          <span aria-hidden="true" style={{ color: BBG.acc }}>{expanded ? '▴' : '▾'}</span>
        </span>
        {summary && (
          <span id={`${panelId}-summary`} title={summary} style={{ ...ellipsis, display: 'block', marginTop: 4, letterSpacing: 0 }}>
            {selected.length > 1 && `(${selected.length}) `}{summary}
          </span>
        )}
      </button>
      <div id={panelId} hidden={!expanded} style={{ padding: '10px 12px' }}>
        {expanded && children}
      </div>
    </div>
  );
}

export function FilterChips({ title, children }) {
  const selected = Children.toArray(children).filter((chip) => chip.props?.on).map((chip) => chip.props.label);
  return (
    <FilterDropdown title={title} selected={selected}>
      <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4 }}>{children}</div>
    </FilterDropdown>
  );
}

export function CountryDropdown({ counts, selected, onToggle, onClear, showCounts = false }) {
  const [query, setQuery] = useState('');
  const available = COUNTRY_FACET.filter(([code]) => counts.has(code) || selected.has(code));
  const empty = COUNTRY_FACET.filter(([code]) => !counts.has(code) && !selected.has(code));
  const term = query.trim().toLowerCase();
  const exact = countryQueryCode(term);
  const matches = [...available, ...empty].filter(([code, label]) => code === exact || label.includes(term));
  if (exact) matches.sort(([a], [b]) => Number(b === exact) - Number(a === exact));
  const labels = available.filter(([code]) => selected.has(code)).map(([, label]) => label);
  return (
    <FilterDropdown title="COUNTRY" selected={labels}>
      <button
        type="button"
        onClick={() => { setQuery(''); onClear(); }}
        style={{
          background: selected.size ? 'transparent' : BBG.acc, color: selected.size ? BBG.ink : '#000',
          border: `1px solid ${BBG.rule2}`, width: '100%', marginBottom: 8, padding: 6, cursor: 'pointer', font: 'inherit',
        }}
      >All countries</button>
      <input
        type="search" aria-label="Find country" placeholder="Find country or code" value={query}
        onChange={(event) => setQuery(event.target.value)}
        style={{
          width: '100%', boxSizing: 'border-box', background: BBG.panel, color: BBG.ink, fontFamily: 'inherit',
          padding: '8px 6px', border: `1px solid ${BBG.rule2}`, marginBottom: 8, fontSize: 12,
        }}
      />
      <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4, maxHeight: 240, overflowY: 'auto' }}>
        {matches.map(([code, label]) => (
          <Chip key={code} on={selected.has(code)} onClick={() => onToggle(code)}
            label={showCounts || !counts.get(code) ? `${label} (${counts.get(code) || 0})` : label} />
        ))}
        {!matches.length && <span role="status" style={{ color: BBG.dim }}>No matching countries</span>}
      </div>
    </FilterDropdown>
  );
}

const METRO_BATCH = 60;

export function MetroDropdown({ counts, selected, onToggle, isMobile }) {
  const [query, setQuery] = useState('');
  const [limit, setLimit] = useState(METRO_BATCH);
  const term = query.trim().toLowerCase();
  const totals = new Map(counts);
  const matching = [
    ...Array.from(selected, (label) => [label, totals.get(label) || 0]),
    ...counts.filter(([label]) => !selected.has(label)),
  ].filter(([label]) => matchesMetro(label, term));
  return (
    <CountedList title="LOCATION · metros" counts={matching.slice(0, limit)} selected={selected}
      onToggle={onToggle} isMobile={isMobile} noun="job"
      search={
        <input type="search" aria-label="Find metro" placeholder="Find city or region" value={query}
          onChange={(event) => { setQuery(event.target.value); setLimit(METRO_BATCH); }}
          style={{
            width: '100%', boxSizing: 'border-box', background: BBG.panel, color: BBG.ink, fontFamily: 'inherit',
            padding: '8px 6px', border: `1px solid ${BBG.rule2}`, marginBottom: 8, fontSize: 12,
          }} />
      }
      more={!matching.length ? <span role="status" style={{ color: BBG.dim }}>No matching metros</span>
        : matching.length > limit && (
          <button type="button" onClick={() => setLimit((n) => n + METRO_BATCH)}
            style={{ font: 'inherit', cursor: 'pointer', width: '100%', minHeight: MIN_TARGET, color: BBG.acc, background: BBG.panel, border: 0 }}>
            Show more ({matching.length - limit})
          </button>
        )}
    />
  );
}

/** A scrollable list of [value, count] rows that doubles as a multi-select facet (HIRING NOW, LOCATION). */
export function CountedList({ title, counts, selected, onToggle, isMobile, noun, search, more }) {
  return (
    <FilterDropdown title={title} selected={[...selected]}>
      {search}
      <div style={{ maxHeight: 220, overflowY: 'auto' }}>
        {counts.map(([co, n]) => {
          const active = selected.has(co);
          return (
            <button
              key={co}
              type="button"
              aria-pressed={active}
              aria-label={`${co}, ${n} ${noun}${n === 1 ? '' : 's'}`}
              title={active ? `clear filter: ${co}` : `filter to ${co}`}
              onClick={() => onToggle(co)}
              style={{
                display: 'flex', alignItems: 'center', justifyContent: 'space-between', width: '100%',
                fontSize: 11, padding: '1px 4px', cursor: 'pointer', fontFamily: 'inherit', textAlign: 'left',
                minHeight: isMobile ? MIN_TARGET + 8 : MIN_TARGET,
                border: 'none',
                background: active ? BBG.panel2 : 'transparent',
                borderLeft: `2px solid ${active ? BBG.acc : 'transparent'}`,
              }}
            >
              <span style={{ color: active ? BBG.acc : BBG.ink }}>{co}</span>
              <span style={{ color: BBG.acc }}>{n}</span>
            </button>
          );
        })}
        {more}
      </div>
    </FilterDropdown>
  );
}
