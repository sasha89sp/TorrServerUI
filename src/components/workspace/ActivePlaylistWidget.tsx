import React, { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { logUiAction } from '../../utils/activityLogger';
import { ArgusIcon } from '../ArgusIcon';

export interface ActivePlaylistOption {
  id: string;
  name: string;
  count?: number;
  isSystem?: boolean;
}

export interface ActivePlaylistControl {
  currentId: string;
  currentName: string;
  currentCount?: number;
  dimmed?: boolean;
  dimmedHint?: string;
  options: ActivePlaylistOption[];
  onSelect: (id: string) => void;
  onManage?: () => void;
}

interface ActivePlaylistWidgetProps {
  control: ActivePlaylistControl;
  variant: 'card' | 'chip';
}

const CARD_STYLE: React.CSSProperties = {
  background: 'var(--card-subtle-bg)',
  border: '1px solid var(--border-soft)',
  borderRadius: 6,
  padding: '5px 9px',
  display: 'flex',
  flexDirection: 'column',
  justifyContent: 'space-between',
  height: 52,
  minWidth: 118,
  maxWidth: 196,
  flexShrink: 0,
  boxSizing: 'border-box',
  cursor: 'pointer',
  textAlign: 'left',
  fontFamily: 'inherit',
};

export const ActivePlaylistWidget: React.FC<ActivePlaylistWidgetProps> = ({
  control,
  variant,
}) => {
  const [open, setOpen] = useState(false);
  const [pos, setPos] = useState<{ left: number; top: number; width: number }>({
    left: 12,
    top: 64,
    width: 240,
  });
  const btnRef = useRef<HTMLButtonElement | null>(null);
  const popRef = useRef<HTMLDivElement | null>(null);

  const updatePos = () => {
    const el = btnRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const width = Math.min(260, Math.max(196, Math.round(rect.width + 44)), window.innerWidth - 16);
    const left = Math.max(8, Math.min(rect.left, window.innerWidth - width - 8));
    const estH = Math.min(340, control.options.length * 32 + 52);
    const top =
      rect.bottom + 6 + estH > window.innerHeight - 8 && rect.top - estH - 6 > 8
        ? rect.top - estH - 6
        : Math.min(window.innerHeight - 80, rect.bottom + 6);
    setPos({ left, top, width });
  };

  useEffect(() => {
    if (!open) return;
    updatePos();
    const onDown = (e: MouseEvent) => {
      const target = e.target as Node | null;
      if (btnRef.current?.contains(target) || popRef.current?.contains(target)) return;
      setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpen(false);
    };
    const onMove = () => setOpen(false);
    window.addEventListener('mousedown', onDown);
    window.addEventListener('keydown', onKey);
    window.addEventListener('resize', onMove);
    return () => {
      window.removeEventListener('mousedown', onDown);
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('resize', onMove);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, control.options.length]);

  const countSuffix = typeof control.currentCount === 'number' ? ` (${control.currentCount})` : '';
  const displayValue = `${control.currentName || 'Все'}${countSuffix}`;
  const isFav = control.currentName.includes('★');
  const toneColor = control.dimmed ? 'var(--text-muted)' : isFav ? 'var(--amber)' : 'var(--accent)';
  const tip = control.dimmed && control.dimmedHint
    ? `${control.dimmedHint}\nТекущий плейлист: ${displayValue}\nНажмите, чтобы вернуться к плейлисту`
    : `Текущий плейлист: ${displayValue}\nНажмите, чтобы выбрать другой плейлист`;

  const handleToggle = () => {
    if (!open) updatePos();
    setOpen((v) => !v);
  };

  const handlePick = (opt: ActivePlaylistOption) => {
    setOpen(false);
    if (opt.id !== control.currentId || control.dimmed) {
      logUiAction('Плейлисты', 'ok', 'Смена плейлиста (верхний виджет)', `${control.currentName} → ${opt.name}`);
      control.onSelect(opt.id);
    }
  };

  return (
    <>
      {variant === 'card' ? (
        <button
          ref={btnRef}
          type="button"
          onClick={handleToggle}
          title={tip}
          data-log-action="Активный плейлист (верхний статус-бар)"
          style={{
            ...CARD_STYLE,
            borderColor: open ? 'rgba(var(--accent-rgb), 0.55)' : 'var(--border-soft)',
          }}
        >
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              gap: 6,
              fontSize: 10,
              color: 'var(--text-dim)',
              whiteSpace: 'nowrap',
            }}
          >
            <span style={{ display: 'inline-flex', alignItems: 'center', gap: 4 }}>
              <span style={{ color: toneColor, display: 'inline-flex', alignItems: 'center' }}>
                <ArgusIcon name="layers" size={11} />
              </span>
              <span>Плейлист</span>
            </span>
            <ArgusIcon name="chevron-down" size={10} />
          </div>
          <span
            className="tnum"
            style={{
              fontSize: 12.2,
              fontWeight: 600,
              color: toneColor,
              whiteSpace: 'nowrap',
              overflow: 'hidden',
              textOverflow: 'ellipsis',
              maxWidth: '100%',
            }}
          >
            {displayValue}
          </span>
        </button>
      ) : (
        <button
          ref={btnRef}
          type="button"
          className="sb-chip clickable"
          onClick={handleToggle}
          title={tip}
          data-log-action="Активный плейлист (верхний статус-бар)"
          style={{ gap: 5, maxWidth: 210 }}
        >
          <span style={{ color: toneColor, display: 'inline-flex', alignItems: 'center' }}>
            <ArgusIcon name="layers" size={12} />
          </span>
          <strong
            className="tnum"
            style={{
              color: toneColor,
              whiteSpace: 'nowrap',
              overflow: 'hidden',
              textOverflow: 'ellipsis',
            }}
          >
            {displayValue}
          </strong>
          <ArgusIcon name="chevron-down" size={10} />
        </button>
      )}

      {open &&
        createPortal(
          <div
            ref={popRef}
            role="menu"
            style={{
              position: 'fixed',
              left: pos.left,
              top: pos.top,
              width: pos.width,
              maxWidth: 'calc(100vw - 16px)',
              maxHeight: 'min(360px, calc(100vh - 24px))',
              overflowY: 'auto',
              zIndex: 1200,
              background: 'var(--bg-elevated)',
              border: '1px solid var(--border-modal)',
              borderRadius: 8,
              boxShadow: '0 16px 40px rgba(0, 0, 0, 0.62)',
              padding: 6,
              display: 'flex',
              flexDirection: 'column',
              gap: 2,
            }}
          >
            <div
              style={{
                fontSize: 10,
                fontWeight: 600,
                color: 'var(--text-dim)',
                padding: '3px 8px 5px',
                borderBottom: '1px solid var(--border-soft)',
                marginBottom: 2,
              }}
            >
              Выбрать плейлист
            </div>
            {control.options.map((opt) => {
              const active = opt.id === control.currentId;
              return (
                <button
                  key={opt.id}
                  type="button"
                  role="menuitemradio"
                  aria-checked={active}
                  onClick={() => handlePick(opt)}
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    gap: 8,
                    width: '100%',
                    padding: '6px 8px',
                    borderRadius: 6,
                    border: 'none',
                    background: active ? 'rgba(var(--accent-rgb), 0.14)' : 'transparent',
                    color: active ? 'var(--accent)' : 'var(--text)',
                    fontSize: 12,
                    fontWeight: active ? 600 : 400,
                    cursor: 'pointer',
                    textAlign: 'left',
                    fontFamily: 'inherit',
                  }}
                >
                  <span
                    style={{
                      display: 'inline-flex',
                      alignItems: 'center',
                      gap: 6,
                      minWidth: 0,
                      overflow: 'hidden',
                    }}
                  >
                    <span style={{ width: 12, display: 'inline-flex', justifyContent: 'center', flexShrink: 0 }}>
                      {active ? <ArgusIcon name="check" size={11} /> : null}
                    </span>
                    <span
                      style={{
                        whiteSpace: 'nowrap',
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                      }}
                    >
                      {opt.name}
                    </span>
                  </span>
                  {typeof opt.count === 'number' && (
                    <span
                      className="mono tnum"
                      style={{ fontSize: 10.5, color: active ? 'var(--accent)' : 'var(--text-dim)', flexShrink: 0 }}
                    >
                      {opt.count}
                    </span>
                  )}
                </button>
              );
            })}
            {control.onManage && (
              <button
                type="button"
                onClick={() => {
                  setOpen(false);
                  control.onManage?.();
                }}
                style={{
                  marginTop: 4,
                  padding: '6px 8px',
                  borderRadius: 6,
                  border: 'none',
                  borderTop: '1px solid var(--border-soft)',
                  background: 'transparent',
                  color: 'var(--text-muted)',
                  fontSize: 11.2,
                  cursor: 'pointer',
                  display: 'flex',
                  alignItems: 'center',
                  gap: 6,
                  textAlign: 'left',
                  fontFamily: 'inherit',
                }}
              >
                <ArgusIcon name="gear" size={11} />
                <span>Настроить плейлисты…</span>
              </button>
            )}
          </div>,
          document.body
        )}
    </>
  );
};
