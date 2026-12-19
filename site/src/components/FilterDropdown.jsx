import { Children, useId, useState } from 'react';
import { BBG } from '../lib/theme.js';
import { ellipsis, sectionLabel } from './ui.jsx';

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
