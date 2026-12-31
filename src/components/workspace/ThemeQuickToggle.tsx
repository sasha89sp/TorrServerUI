import React, { useEffect, useRef, useState } from 'react';
import { ARGUS_THEMES } from '../../data/argusCatalog';
import type { DesignConfig, ThemeId } from '../../types/argus';
import { logUiAction } from '../../utils/activityLogger';
import { ArgusIcon } from '../ArgusIcon';

interface ThemeQuickToggleProps {
  design: DesignConfig;
  variant?: 'card' | 'chip';
  onUpdateDesign: (next: DesignConfig) => void;
  onToast?: (msg: string) => void;
}

const LAST_DARK_KEY = 'asrx.last_dark_theme';

function getSavedDarkTheme(current: ThemeId): ThemeId {
  try {
    const raw = window.localStorage.getItem(LAST_DARK_KEY) as ThemeId | null;
    if (raw && ARGUS_THEMES[raw] && !ARGUS_THEMES[raw].light) {
      return raw;
    }
  } catch {
    // ignore storage errors
  }
  return ARGUS_THEMES[current] && !ARGUS_THEMES[current].light ? current : 'argus_graphite';
}

export const ThemeQuickToggle: React.FC<ThemeQuickToggleProps> = ({
  design,
  variant = 'card',
  onUpdateDesign,
  onToast,
}) => {
  const curTheme = ARGUS_THEMES[design.theme] || ARGUS_THEMES.argus_graphite;
  const isLight = curTheme.light;

  const btnRef = useRef<HTMLButtonElement | null>(null);
  const menuRef = useRef<HTMLDivElement | null>(null);
  const [menuOpen, setMenuOpen] = useState(false);
  const [menuPos, setMenuPos] = useState<{ top: number; right: number }>({ top: 96, right: 12 });

  useEffect(() => {
    if (!menuOpen) return;
    const onDown = (e: MouseEvent) => {
      if (
        menuRef.current &&
        !menuRef.current.contains(e.target as Node) &&
        btnRef.current &&
        !btnRef.current.contains(e.target as Node)
      ) {
        setMenuOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setMenuOpen(false);
    };
    window.addEventListener('mousedown', onDown);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('mousedown', onDown);
      window.removeEventListener('keydown', onKey);
    };
  }, [menuOpen]);

  const applyTheme = (nextId: ThemeId, source: string) => {
    const spec = ARGUS_THEMES[nextId];
    if (!spec) return;
    if (!spec.light) {
      try {
        window.localStorage.setItem(LAST_DARK_KEY, nextId);
      } catch {
        // ignore
      }
    }
    if (design.theme === nextId) return;
    onUpdateDesign({ ...design, theme: nextId });
    logUiAction('Тема', 'ok', `Тема: ${spec.name}`, `${source} (${design.theme} → ${nextId})`);
    onToast?.(`Тема оформления: ${spec.name}`);
  };

  const handleQuickToggle = (e: React.MouseEvent) => {
    e.stopPropagation();
    if (!isLight) {
      try {
        window.localStorage.setItem(LAST_DARK_KEY, design.theme);
      } catch {
        // ignore
      }
      applyTheme('light_mica', 'Быстрый переключатель (Тёмная → Светлая)');
    } else {
      const darkTarget = getSavedDarkTheme(design.theme);
      applyTheme(darkTarget, 'Быстрый переключатель (Светлая → Тёмная)');
    }
  };

  const handleOpenMenu = (e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    if (btnRef.current) {
      const rect = btnRef.current.getBoundingClientRect();
      const estH = 260;
      const openUp = rect.bottom + estH + 10 > window.innerHeight && rect.top > estH;
      setMenuPos({
        top: openUp
          ? Math.max(8, Math.round(rect.top - estH - 6))
          : Math.min(Math.max(8, Math.round(rect.bottom + 6)), Math.max(8, window.innerHeight - estH - 8)),
        right: Math.max(8, Math.round(window.innerWidth - rect.right)),
      });
    }
    setMenuOpen((prev) => !prev);
  };

  const tooltip = [
    `Тема: ${curTheme.name} (${isLight ? 'Светлая' : 'Тёмная'})`,
    'ЛКМ: быстро Тёмная ↔ Светлая',
    'ПКМ: выбрать из 6 встроенных тем',
  ].join('\n');

  const iconColor = isLight ? 'var(--amber)' : 'var(--accent)';

  return (
    <>
      {variant === 'card' ? (
        <button
          ref={btnRef}
          type="button"
          onClick={handleQuickToggle}
          onContextMenu={handleOpenMenu}
          title={tooltip}
          aria-label={`Переключить тему (сейчас: ${curTheme.name})`}
          data-log-action="Переключение темы"
          style={{
            background: 'var(--card-subtle-bg)',
            border: `1px solid ${menuOpen ? 'var(--accent)' : 'var(--border-soft)'}`,
            borderRadius: 6,
            padding: '5px 9px',
            display: 'flex',
            flexDirection: 'column',
            justifyContent: 'space-between',
            alignItems: 'center',
            height: 52,
            minWidth: 52,
            flexShrink: 0,
            boxSizing: 'border-box',
            cursor: 'pointer',
          }}
        >
          <span
            style={{
              fontSize: 10,
              color: 'var(--text-dim)',
              whiteSpace: 'nowrap',
              lineHeight: 1.1,
            }}
          >
            Тема
          </span>
          <span
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              gap: 4,
              color: iconColor,
              fontSize: 11.5,
              fontWeight: 600,
              whiteSpace: 'nowrap',
            }}
          >
            <ArgusIcon name={isLight ? 'sun' : 'moon'} size={13} />
            <span style={{ color: 'var(--text)' }}>{isLight ? 'Свет' : 'Тьма'}</span>
          </span>
        </button>
      ) : (
        <button
          ref={btnRef}
          type="button"
          className="sb-chip clickable"
          onClick={handleQuickToggle}
          onContextMenu={handleOpenMenu}
          title={tooltip}
          aria-label={`Переключить тему (сейчас: ${curTheme.name})`}
          data-log-action="Переключение темы"
          style={{ gap: 5 }}
        >
          <span style={{ color: iconColor, display: 'inline-flex', alignItems: 'center' }}>
            <ArgusIcon name={isLight ? 'sun' : 'moon'} size={12} />
          </span>
          <strong style={{ fontWeight: 500 }}>{isLight ? 'Светл.' : 'Тёмн.'}</strong>
        </button>
      )}

      {menuOpen && (
        <div
          ref={menuRef}
          className="vt-ctx-menu"
          style={{
            position: 'fixed',
            top: menuPos.top,
            right: menuPos.right,
            width: 'min(220px, calc(100vw - 16px))',
            maxHeight: 'calc(100vh - 16px)',
            overflowY: 'auto',
            zIndex: 440,
            padding: 4,
          }}
        >
          <div
            style={{
              padding: '4px 8px 5px',
              fontSize: 10.5,
              color: 'var(--text-dim)',
              borderBottom: '1px solid var(--border-soft)',
              marginBottom: 3,
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
            }}
          >
            <span>Тема оформления</span>
            <span className="mono">{isLight ? 'Light' : 'Dark'}</span>
          </div>
          {(Object.keys(ARGUS_THEMES) as ThemeId[]).map((id) => {
            const t = ARGUS_THEMES[id];
            const active = design.theme === id;
            return (
              <button
                key={id}
                type="button"
                className="vt-ctx-item"
                style={{
                  justifyContent: 'space-between',
                  color: active ? 'var(--accent)' : undefined,
                  background: active ? 'rgba(var(--accent-rgb), 0.1)' : undefined,
                  fontWeight: active ? 600 : 400,
                }}
                onClick={() => {
                  setMenuOpen(false);
                  applyTheme(id, 'Меню тем');
                }}
              >
                <span style={{ display: 'inline-flex', alignItems: 'center', gap: 7, minWidth: 0 }}>
                  <span style={{ display: 'inline-flex', gap: 2, flexShrink: 0 }}>
                    <span
                      style={{
                        width: 9,
                        height: 9,
                        borderRadius: 99,
                        background: t.base,
                        border: '1px solid var(--border)',
                      }}
                    />
                    <span
                      style={{
                        width: 9,
                        height: 9,
                        borderRadius: 99,
                        background: t.table,
                        border: '1px solid var(--border)',
                      }}
                    />
                  </span>
                  <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                    {t.name}
                  </span>
                </span>
                {active && <ArgusIcon name="check" size={12} />}
              </button>
            );
          })}
        </div>
      )}
    </>
  );
};
