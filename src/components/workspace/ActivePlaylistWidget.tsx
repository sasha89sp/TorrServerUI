import React, { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { logUiAction } from '../../utils/activityLogger';
import { ArgusIcon } from '../ArgusIcon';

export interface ActivePlaylistOption {
  id: string;
  name: string;
  count?: number;
  isSystem?: boolean;
  isLampa?: boolean;
  lampaTargetId?: string;
}

export interface ActivePlaylistControl {
  currentId: string;
  currentName: string;
  currentCount?: number;
  dimmed?: boolean;
  dimmedHint?: string;
  options: ActivePlaylistOption[];
  onSelect: (id: string) => void;
  /** Клик по левой части: сразу перейти к текущему плейлисту без раскрытия списка */
  onPrimaryClick?: () => void;
  onManage?: () => void;
  /** Клик по иконке телевизора в раскрытом списке: переключить источник Lampa TV, не закрывая меню */
  onToggleLampa?: (lampaTargetId: string) => void;
}

interface ActivePlaylistWidgetProps {
  control: ActivePlaylistControl;
  variant: 'card' | 'chip';
}

const CARD_WRAP_STYLE: React.CSSProperties = {
  background: 'var(--card-subtle-bg)',
  border: '1px solid var(--border-soft)',
  borderRadius: 6,
  display: 'flex',
  alignItems: 'stretch',
  height: 52,
  minWidth: 132,
  maxWidth: 224,
  flexShrink: 0,
  boxSizing: 'border-box',
  overflow: 'hidden',
};

const SEG_BTN_BASE: React.CSSProperties = {
  border: 'none',
  background: 'transparent',
  color: 'inherit',
  fontFamily: 'inherit',
  cursor: 'pointer',
  margin: 0,
};

export const ActivePlaylistWidget: React.FC<ActivePlaylistWidgetProps> = ({
  control,
  variant,
}) => {
  const [open, setOpen] = useState(false);
  const [hoveredLampaId, setHoveredLampaId] = useState<string | null>(null);
  const [pos, setPos] = useState<{ left: number; top: number; width: number }>({
    left: 12,
    top: 64,
    width: 240,
  });
  const wrapRef = useRef<HTMLDivElement | null>(null);
  const popRef = useRef<HTMLDivElement | null>(null);

  const updatePos = () => {
    const el = wrapRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const minW = control.onToggleLampa ? 228 : 196;
    const maxW = control.onToggleLampa ? 286 : 260;
    const width = Math.min(maxW, Math.max(minW, Math.round(rect.width + 64)), window.innerWidth - 16);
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
      if (wrapRef.current?.contains(target) || popRef.current?.contains(target)) return;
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
  const primaryTip =
    control.dimmed && control.dimmedHint
      ? `${control.dimmedHint}\nТекущий плейлист: ${displayValue}\nНажмите, чтобы вернуться к плейлисту`
      : `Текущий плейлист: ${displayValue}\nНажмите, чтобы перейти к плейлисту`;
  const chevronTip = 'Открыть список плейлистов';

  const handleToggleMenu = () => {
    const nextOpen = !open;
    if (nextOpen) {
      updatePos();
      logUiAction(
        'Плейлисты',
        'ok',
        'Меню плейлистов открыто (верхний виджет)',
        `пунктов=${control.options.length} · текущий=${control.currentName} · dimmed=${Boolean(control.dimmed)}`
      );
    }
    setOpen(nextOpen);
  };

  const handlePrimaryClick = () => {
    setOpen(false);
    if (control.onPrimaryClick) {
      logUiAction(
        'Плейлисты',
        'ok',
        control.dimmed
          ? 'Возврат в плейлист (левый клик)'
          : 'Переход к плейлисту (левый клик)',
        `${control.currentName}`
      );
      control.onPrimaryClick();
      return;
    }
    if (control.dimmed) {
      logUiAction('Плейлисты', 'ok', 'Возврат в плейлист (левый клик)', `${control.currentName}`);
      control.onSelect(control.currentId);
    }
  };

  const handlePick = (opt: ActivePlaylistOption) => {
    setOpen(false);
    if (opt.id !== control.currentId || control.dimmed) {
      logUiAction('Плейлисты', 'ok', 'Смена плейлиста (верхний виджет)', `${control.currentName} → ${opt.name}`);
      control.onSelect(opt.id);
    }
  };

  const borderColor = open ? 'rgba(var(--accent-rgb), 0.55)' : 'var(--border-soft)';

  return (
    <>
      {variant === 'card' ? (
        <div
          ref={wrapRef}
          role="group"
          aria-label="Плейлист"
          className="argus-split-card"
          style={{ ...CARD_WRAP_STYLE, borderColor }}
        >
          <button
            type="button"
            className="argus-split-seg"
            onClick={handlePrimaryClick}
            title={primaryTip}
            data-log-action="Активный плейлист (переход)"
            style={{
              ...SEG_BTN_BASE,
              flex: 1,
              minWidth: 0,
              display: 'flex',
              flexDirection: 'column',
              justifyContent: 'space-between',
              padding: '5px 8px 5px 9px',
              textAlign: 'left',
            }}
          >
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: 4,
                fontSize: 10,
                color: 'var(--text-dim)',
                whiteSpace: 'nowrap',
              }}
            >
              <span style={{ color: toneColor, display: 'inline-flex', alignItems: 'center' }}>
                <ArgusIcon name="layers" size={11} />
              </span>
              <span>Плейлист</span>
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
          <button
            type="button"
            className="argus-split-seg argus-split-chev"
            onClick={handleToggleMenu}
            title={chevronTip}
            aria-label={chevronTip}
            aria-expanded={open}
            aria-haspopup="menu"
            data-log-action="Активный плейлист (список)"
            style={{
              ...SEG_BTN_BASE,
              width: 28,
              flexShrink: 0,
              display: 'inline-flex',
              alignItems: 'center',
              justifyContent: 'center',
              borderLeft: '1px solid var(--border-soft)',
              color: open ? 'var(--accent)' : 'var(--text-muted)',
            }}
          >
            <span
              style={{
                display: 'inline-flex',
                transform: open ? 'rotate(180deg)' : 'none',
                transition: 'transform 0.14s ease',
              }}
            >
              <ArgusIcon name="chevron-down" size={11} />
            </span>
          </button>
        </div>
      ) : (
        <div
          ref={wrapRef}
          role="group"
          aria-label="Плейлист"
          className="sb-chip argus-split-chip"
          style={{
            padding: 0,
            gap: 0,
            maxWidth: 224,
            overflow: 'hidden',
            borderColor: open ? 'rgba(var(--accent-rgb), 0.5)' : undefined,
          }}
        >
          <button
            type="button"
            className="argus-split-seg"
            onClick={handlePrimaryClick}
            title={primaryTip}
            data-log-action="Активный плейлист (переход)"
            style={{
              ...SEG_BTN_BASE,
              display: 'inline-flex',
              alignItems: 'center',
              gap: 5,
              height: '100%',
              padding: '0 7px 0 9px',
              minWidth: 0,
              flex: 1,
            }}
          >
            <span style={{ color: toneColor, display: 'inline-flex', alignItems: 'center', flexShrink: 0 }}>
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
          </button>
          <button
            type="button"
            className="argus-split-seg argus-split-chev"
            onClick={handleToggleMenu}
            title={chevronTip}
            aria-label={chevronTip}
            aria-expanded={open}
            aria-haspopup="menu"
            data-log-action="Активный плейлист (список)"
            style={{
              ...SEG_BTN_BASE,
              display: 'inline-flex',
              alignItems: 'center',
              justifyContent: 'center',
              width: 24,
              height: '100%',
              flexShrink: 0,
              borderLeft: '1px solid var(--border-soft)',
              color: open ? 'var(--accent)' : 'var(--text-muted)',
            }}
          >
            <span
              style={{
                display: 'inline-flex',
                transform: open ? 'rotate(180deg)' : 'none',
                transition: 'transform 0.14s ease',
              }}
            >
              <ArgusIcon name="chevron-down" size={10} />
            </span>
          </button>
        </div>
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
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                gap: 6,
                fontSize: 10,
                fontWeight: 600,
                color: 'var(--text-dim)',
                padding: '3px 8px 5px',
                borderBottom: '1px solid var(--border-soft)',
                marginBottom: 2,
              }}
            >
              <span>Выбрать плейлист</span>
              {control.onToggleLampa && (
                <span style={{ fontWeight: 500, opacity: 0.85 }}>TV = Lampa</span>
              )}
            </div>
            {control.options.map((opt) => {
              const active = opt.id === control.currentId;
              const canToggleLampa = Boolean(control.onToggleLampa && opt.lampaTargetId !== undefined);
              const lampaHovered = hoveredLampaId === opt.id;
              const lampaTip = opt.isLampa
                ? opt.lampaTargetId
                  ? 'Сейчас передаётся на Lampa TV (нажмите, чтобы передавать «Все»)'
                  : 'Сейчас передаются все раздачи на Lampa TV'
                : opt.lampaTargetId
                  ? `Передавать «${opt.name}» на Lampa TV`
                  : 'Передавать все раздачи на Lampa TV';
              return (
                <div
                  key={opt.id}
                  role="none"
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    gap: 4,
                    width: '100%',
                    borderRadius: 6,
                    background: active ? 'rgba(var(--accent-rgb), 0.14)' : 'transparent',
                  }}
                >
                  <button
                    type="button"
                    role="menuitemradio"
                    aria-checked={active}
                    aria-label={typeof opt.count === 'number' ? `${opt.name} (${opt.count})${opt.isLampa ? ' — Lampa TV' : ''}` : opt.name}
                    data-log-action={typeof opt.count === 'number' ? `${opt.name} (${opt.count})` : opt.name}
                    onClick={() => handlePick(opt)}
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      gap: 8,
                      flex: 1,
                      minWidth: 0,
                      padding: canToggleLampa ? '6px 4px 6px 8px' : '6px 8px',
                      borderRadius: 6,
                      border: 'none',
                      background: 'transparent',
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
                      {!canToggleLampa && opt.isLampa && (
                        <span
                          title="Передаётся на Lampa TV"
                          aria-hidden="true"
                          style={{
                            display: 'inline-flex',
                            alignItems: 'center',
                            flexShrink: 0,
                            color: 'var(--accent)',
                            opacity: 0.95,
                          }}
                        >
                          <ArgusIcon name="tv" size={11} />
                        </span>
                      )}
                    </span>
                    {typeof opt.count === 'number' && (
                      <span
                        className="mono tnum"
                        style={{ fontSize: 10.5, color: active ? 'var(--accent)' : 'var(--text-dim)', flexShrink: 0 }}
                      >
                        {' '}
                        {opt.count}
                      </span>
                    )}
                  </button>
                  {canToggleLampa && (
                    <button
                      type="button"
                      title={lampaTip}
                      aria-label={lampaTip}
                      aria-pressed={Boolean(opt.isLampa)}
                      data-log-action={`Lampa TV: ${opt.name}`}
                      onMouseEnter={() => setHoveredLampaId(opt.id)}
                      onMouseLeave={() => setHoveredLampaId((prev) => (prev === opt.id ? null : prev))}
                      onClick={(e) => {
                        e.stopPropagation();
                        logUiAction(
                          'Lampa TV',
                          'ok',
                          'Переключение плейлиста Lampa TV (верхний виджет)',
                          `${opt.name} → ${opt.isLampa && opt.lampaTargetId ? 'Все' : opt.name}`
                        );
                        control.onToggleLampa?.(opt.lampaTargetId ?? '');
                      }}
                      style={{
                        display: 'inline-flex',
                        alignItems: 'center',
                        justifyContent: 'center',
                        width: 24,
                        height: 24,
                        marginRight: 4,
                        flexShrink: 0,
                        borderRadius: 5,
                        border: opt.isLampa
                          ? '1px solid rgba(var(--accent-rgb), 0.45)'
                          : lampaHovered
                            ? '1px solid var(--border)'
                            : '1px solid transparent',
                        background: opt.isLampa
                          ? 'rgba(var(--accent-rgb), 0.16)'
                          : lampaHovered
                            ? 'var(--bg-row-hover)'
                            : 'transparent',
                        color: opt.isLampa
                          ? 'var(--accent)'
                          : lampaHovered
                            ? 'var(--text)'
                            : 'var(--text-dim)',
                        opacity: opt.isLampa ? 1 : lampaHovered ? 0.95 : 0.45,
                        cursor: 'pointer',
                        transition: 'opacity 0.14s ease, background 0.14s ease, border-color 0.14s ease',
                      }}
                    >
                      <ArgusIcon name="tv" size={12} />
                    </button>
                  )}
                </div>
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
