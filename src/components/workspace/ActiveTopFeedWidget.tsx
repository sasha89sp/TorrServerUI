import React, { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { logUiAction } from '../../utils/activityLogger';
import { ArgusIcon } from '../ArgusIcon';

export interface ActiveTopFeedOption {
  id: string;
  label: string;
  icon: string;
  title?: string;
  group?: string;
}

export interface ActiveTopFeedControl {
  eyebrow: string;
  menuTitle: string;
  currentId: string;
  currentLabel: string;
  currentIcon?: string;
  isActiveFeed: boolean;
  /** Метка последнего выбранного топа для показа в неактивном состоянии */
  inactiveLabel?: string;
  inactiveIcon?: string;
  primaryTitle?: string;
  busy?: boolean;
  count?: number;
  resetId?: string;
  resetLabel?: string;
  resetIcon?: string;
  resetTitle?: string;
  options: ActiveTopFeedOption[];
  onSelect: (id: string) => void;
  /** Клик по левой части: перейти к последнему топу или обновить текущий активный */
  onPrimaryClick?: () => void;
  onReset?: () => void;
}

interface ActiveTopFeedWidgetProps {
  control: ActiveTopFeedControl;
  variant: 'card' | 'chip';
  logAction: string;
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

export const ActiveTopFeedWidget: React.FC<ActiveTopFeedWidgetProps> = ({
  control,
  variant,
  logAction,
}) => {
  const [open, setOpen] = useState(false);
  const [pos, setPos] = useState<{ left: number; top: number; width: number }>({
    left: 12,
    top: 64,
    width: 248,
  });
  const wrapRef = useRef<HTMLDivElement | null>(null);
  const popRef = useRef<HTMLDivElement | null>(null);

  const updatePos = () => {
    const el = wrapRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const width = Math.min(268, Math.max(210, Math.round(rect.width + 52)), window.innerWidth - 16);
    const left = Math.max(8, Math.min(rect.left, window.innerWidth - width - 8));
    const groupCount = new Set(control.options.map((o) => o.group).filter(Boolean)).size;
    const itemCount = control.options.length + (control.onReset ? 1 : 0);
    const estH = Math.min(480, itemCount * 30 + groupCount * 22 + 52);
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

  const countSuffix =
    control.busy
      ? ' …'
      : control.isActiveFeed && typeof control.count === 'number'
        ? ` (${control.count})`
        : '';

  const faceLabel = control.isActiveFeed
    ? control.currentLabel
    : control.inactiveLabel || control.currentLabel;
  const displayValue = `${faceLabel}${countSuffix}`;
  const toneColor = control.isActiveFeed ? 'var(--amber)' : 'var(--text-muted)';
  const iconName = control.isActiveFeed
    ? control.currentIcon || 'flame'
    : control.inactiveIcon || control.currentIcon || 'sparkles';

  const primaryTip =
    control.primaryTitle ||
    (control.isActiveFeed
      ? `${control.eyebrow}: ${displayValue}\nНажмите, чтобы обновить подборку`
      : `${control.eyebrow}: «${faceLabel}»\nНажмите, чтобы открыть последний выбранный топ`);
  const chevronTip = `Открыть список «${control.menuTitle}»`;

  const handleToggleMenu = () => {
    const nextOpen = !open;
    if (nextOpen) {
      updatePos();
      const groups = new Set(control.options.map((o) => o.group).filter(Boolean));
      logUiAction(
        'Навигация',
        'ok',
        `Меню «${control.eyebrow}» открыто`,
        `пунктов=${control.options.length} · групп=${groups.size} · текущая=${control.currentId}`
      );
    }
    setOpen(nextOpen);
  };

  const handlePrimaryClick = () => {
    setOpen(false);
    if (control.onPrimaryClick) {
      logUiAction(
        'Навигация',
        'ok',
        control.isActiveFeed
          ? `Обновление топа «${control.eyebrow}»`
          : `Быстрый переход к топу «${control.eyebrow}»`,
        `цель=${faceLabel} · active=${control.isActiveFeed}`
      );
      control.onPrimaryClick();
      return;
    }
    handleToggleMenu();
  };

  const handleReset = () => {
    setOpen(false);
    if (control.onReset) {
      logUiAction('Навигация', 'ok', `Сброс ${control.eyebrow}`, control.resetLabel || 'Сброс');
      control.onReset();
    }
  };

  const handlePick = (opt: ActiveTopFeedOption) => {
    setOpen(false);
    if (opt.id === control.currentId && control.onReset && control.isActiveFeed) {
      logUiAction('Навигация', 'ok', `Повторный клик ${control.eyebrow} → сброс`, opt.label);
      control.onReset();
      return;
    }
    logUiAction('Навигация', 'ok', `Выбрано в «${control.eyebrow}»`, opt.label);
    control.onSelect(opt.id);
  };

  const borderColor = open
    ? 'rgba(var(--accent-rgb), 0.55)'
    : control.isActiveFeed
      ? 'rgba(245, 158, 11, 0.45)'
      : 'var(--border-soft)';

  return (
    <>
      {variant === 'card' ? (
        <div
          ref={wrapRef}
          role="group"
          aria-label={control.eyebrow}
          className="argus-split-card"
          style={{ ...CARD_WRAP_STYLE, borderColor }}
        >
          <button
            type="button"
            className="argus-split-seg"
            onClick={handlePrimaryClick}
            title={primaryTip}
            data-log-action={`${logAction} (переход/обновление)`}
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
                <ArgusIcon name={iconName} size={11} />
              </span>
              <span>{control.eyebrow}</span>
            </div>
            <span
              className="tnum"
              style={{
                fontSize: 12.2,
                fontWeight: control.isActiveFeed ? 600 : 500,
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
            data-log-action={`${logAction} (список)`}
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
          aria-label={control.eyebrow}
          className="sb-chip argus-split-chip"
          style={{
            padding: 0,
            gap: 0,
            maxWidth: 230,
            overflow: 'hidden',
            borderColor: open
              ? 'rgba(var(--accent-rgb), 0.5)'
              : control.isActiveFeed
                ? 'rgba(245, 158, 11, 0.38)'
                : undefined,
          }}
        >
          <button
            type="button"
            className="argus-split-seg"
            onClick={handlePrimaryClick}
            title={primaryTip}
            data-log-action={`${logAction} (переход/обновление)`}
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
              <ArgusIcon name={iconName} size={12} />
            </span>
            <strong
              className="tnum"
              style={{
                color: toneColor,
                fontWeight: control.isActiveFeed ? 600 : 500,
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
            data-log-action={`${logAction} (список)`}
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
              maxHeight: 'min(480px, calc(100vh - 24px))',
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
              <span>{control.menuTitle}</span>
              {control.isActiveFeed && control.onReset && (
                <button
                  type="button"
                  onClick={handleReset}
                  style={{
                    border: 'none',
                    background: 'transparent',
                    color: 'var(--accent)',
                    fontSize: 10,
                    fontWeight: 600,
                    cursor: 'pointer',
                    padding: 0,
                    fontFamily: 'inherit',
                  }}
                >
                  Сбросить
                </button>
              )}
            </div>

            {control.onReset && control.resetLabel && (
              <button
                type="button"
                role="menuitemradio"
                aria-checked={!control.isActiveFeed}
                onClick={handleReset}
                title={control.resetTitle}
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  gap: 8,
                  width: '100%',
                  padding: '6px 8px',
                  borderRadius: 6,
                  border: 'none',
                  background: !control.isActiveFeed ? 'rgba(var(--accent-rgb), 0.14)' : 'transparent',
                  color: !control.isActiveFeed ? 'var(--accent)' : 'var(--text)',
                  fontSize: 12,
                  fontWeight: !control.isActiveFeed ? 600 : 400,
                  cursor: 'pointer',
                  textAlign: 'left',
                  fontFamily: 'inherit',
                }}
              >
                <span style={{ display: 'inline-flex', alignItems: 'center', gap: 7, minWidth: 0 }}>
                  <ArgusIcon name={control.resetIcon || 'layers'} size={13} />
                  <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                    {control.resetLabel}
                  </span>
                </span>
                {!control.isActiveFeed && <ArgusIcon name="check" size={12} />}
              </button>
            )}

            {control.options.map((opt, idx) => {
              const prevGroup = idx > 0 ? control.options[idx - 1].group : undefined;
              const showGroupHeader = Boolean(opt.group && opt.group !== prevGroup);
              const active = opt.id === control.currentId && (control.isActiveFeed || !control.onReset);
              return (
                <React.Fragment key={opt.id}>
                  {showGroupHeader && (
                    <div
                      style={{
                        fontSize: 9.5,
                        fontWeight: 600,
                        letterSpacing: '0.03em',
                        textTransform: 'uppercase',
                        color: 'var(--text-dim)',
                        padding: idx === 0 ? '4px 8px 2px' : '7px 8px 2px',
                        marginTop: idx === 0 ? 0 : 4,
                        borderTop: idx === 0 ? 'none' : '1px solid var(--border-soft)',
                      }}
                    >
                      {opt.group}
                    </div>
                  )}
                  <button
                    type="button"
                    role="menuitemradio"
                    aria-checked={active}
                    onClick={() => handlePick(opt)}
                    title={opt.title}
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      gap: 8,
                      width: '100%',
                      padding: '6px 8px',
                      borderRadius: 6,
                      border: 'none',
                      background: active ? 'rgba(245, 158, 11, 0.14)' : 'transparent',
                      color: active ? 'var(--amber)' : 'var(--text)',
                      fontSize: 12,
                      fontWeight: active ? 600 : 400,
                      cursor: 'pointer',
                      textAlign: 'left',
                      fontFamily: 'inherit',
                    }}
                  >
                    <span style={{ display: 'inline-flex', alignItems: 'center', gap: 7, minWidth: 0 }}>
                      <ArgusIcon name={opt.icon} size={13} />
                      <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                        {opt.label}
                      </span>
                    </span>
                    {active && <ArgusIcon name="check" size={12} />}
                  </button>
                </React.Fragment>
              );
            })}
          </div>,
          document.body
        )}
    </>
  );
};
