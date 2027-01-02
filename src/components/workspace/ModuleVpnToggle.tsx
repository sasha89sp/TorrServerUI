import React, { useEffect, useState } from 'react';
import {
  parityBridge,
  type ModuleVpnKey,
  type ModuleVpnMode,
  type ModuleVpnStatus,
} from '../../api/parityBridge';
import { logUiAction } from '../../utils/activityLogger';

export const MODULE_LABELS: Record<ModuleVpnKey, string> = {
  hum: 'Hum',
  libreget: 'LibreGet',
  music: 'Музыка',
  search: 'Поиск',
  movies: 'Фильмы',
  torrents: 'Торренты',
  rqbit: 'Торренты RQbit',
  lampa: 'Лампа',
  community: 'Сообщества',
};

const SCOPE_NOTES: Record<ModuleVpnKey, string> = {
  hum: 'Все сетевые запросы вкладки',
  libreget: 'Все сетевые запросы вкладки',
  music: 'Все сетевые запросы вкладки',
  search: 'Все сетевые запросы вкладки',
  movies: 'Метаданные, постеры и трекеры (P2P напрямую)',
  torrents: 'Метаданные, постеры и трекеры (P2P напрямую)',
  rqbit: 'Метаданные, постеры и трекеры (P2P напрямую)',
  lampa: 'Прокси постеров для ТВ (видеопоток LAN напрямую)',
  community: 'Все сетевые запросы вкладки',
};

const NEXT_MODE: Record<ModuleVpnMode, ModuleVpnMode> = {
  auto: 'vpn',
  vpn: 'direct',
  direct: 'auto',
};

export const MODE_LABEL: Record<ModuleVpnMode, string> = {
  auto: 'Авто',
  vpn: 'VPN',
  direct: 'Прямое',
};

export function resolveModuleVpnKeyFromTab(tab: string): ModuleVpnKey | null {
  switch (tab) {
    case 'hum':
      return 'hum';
    case 'libreget':
      return 'libreget';
    case 'music':
    case 'my_wave':
    case 'my_wave_sub':
    case 'my_tracks':
    case 'queue':
    case 'music_playlists':
      return 'music';
    case 'search':
    case 'search_and_top':
    case 'top':
      return 'search';
    case 'releases':
    case 'history':
    case 'favorites':
      return 'movies';
    case 'offline_downloads':
      return 'torrents';
    case 'rqbit':
    case 'rqbit_downloads':
      return 'rqbit';
    case 'lampa':
    case 'lampa_tv':
      return 'lampa';
    case 'community':
      return 'community';
    default:
      return null;
  }
}

interface ModuleVpnToggleProps {
  module: ModuleVpnKey;
  variant?: 'chip' | 'card';
  compact?: boolean;
  onToast?: (msg: string) => void;
}

const listeners = new Set<() => void>();
let sharedRoutes: Record<string, ModuleVpnStatus> = {};
let sharedLoaded = false;

export function notifyModuleVpnRoutesChanged(updated?: ModuleVpnStatus): void {
  if (updated) {
    sharedRoutes = { ...sharedRoutes, [updated.module]: updated };
  }
  listeners.forEach((fn) => fn());
}

export function useModuleVpnRoute(module: ModuleVpnKey, onToast?: (msg: string) => void) {
  const [status, setStatus] = useState<ModuleVpnStatus | null>(() => sharedRoutes[module] || null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let alive = true;
    const syncLocal = () => {
      if (alive && sharedRoutes[module]) {
        setStatus(sharedRoutes[module]);
      }
    };
    listeners.add(syncLocal);
    if (!sharedLoaded) {
      sharedLoaded = true;
      void parityBridge
        .getAllModuleVpnRoutes()
        .then((list) => {
          const next: Record<string, ModuleVpnStatus> = {};
          for (const item of list) next[item.module] = item;
          sharedRoutes = next;
          listeners.forEach((fn) => fn());
        })
        .catch(() => {
          sharedLoaded = false;
        });
    } else {
      syncLocal();
    }
    return () => {
      alive = false;
      listeners.delete(syncLocal);
    };
  }, [module]);

  const mode: ModuleVpnMode =
    status?.mode === 'vpn' || status?.mode === 'direct' ? status.mode : 'auto';
  const eff = status?.effective_route || 'direct';
  const hasWarn = Boolean(status?.warning);
  const effText = eff === 'vpn' ? 'AWG' : eff === 'tor' ? 'Tor' : 'Прямое';
  const colorVar = hasWarn
    ? 'var(--amber)'
    : eff === 'vpn'
      ? 'var(--accent)'
      : eff === 'tor'
        ? 'var(--purple)'
        : mode === 'direct'
          ? 'var(--text-muted)'
          : 'var(--emerald)';
  const label = mode === 'direct' && eff === 'direct' ? 'Прямое' : `${MODE_LABEL[mode]} · ${effText}`;
  const tooltip = [
    `${MODULE_LABELS[module]} — маршрут VPN: ${MODE_LABEL[mode]} (активно: ${effText})`,
    status?.scope_note || SCOPE_NOTES[module],
    status?.warning ? `Внимание: ${status.warning}` : '',
    'Клик: переключить Авто → VPN → Прямое',
  ]
    .filter(Boolean)
    .join('\n');

  const setMode = (next: ModuleVpnMode, e?: React.MouseEvent) => {
    e?.stopPropagation();
    if (busy || next === mode) return;
    setBusy(true);
    void parityBridge
      .setModuleVpnMode(module, next)
      .then((res) => {
        notifyModuleVpnRoutesChanged(res);
        setStatus(res);
        const effRu = res.effective_route === 'vpn' ? 'AWG' : res.effective_route === 'tor' ? 'Tor' : 'Прямое';
        logUiAction(
          'VPN',
          res.warning ? 'warn' : 'ok',
          `Маршрут «${MODULE_LABELS[module]}»: ${MODE_LABEL[next]}`,
          `Активно: ${effRu}${res.warning ? ` (${res.warning})` : ''}`
        );
        onToast?.(
          res.warning
            ? `${MODULE_LABELS[module]}: ${MODE_LABEL[next]} (${res.warning})`
            : `${MODULE_LABELS[module]}: маршрут «${MODE_LABEL[next]}» (${effRu})`
        );
      })
      .finally(() => setBusy(false));
  };

  const cycleMode = (e?: React.MouseEvent) => {
    setMode(NEXT_MODE[mode], e);
  };

  return { status, mode, eff, effText, hasWarn, colorVar, label, tooltip, busy, setMode, cycleMode };
}

export const ModuleVpnToggle: React.FC<ModuleVpnToggleProps> = ({
  module,
  variant = 'chip',
  compact = false,
  onToast,
}) => {
  const { mode, eff, hasWarn, colorVar, label, tooltip, busy, cycleMode } = useModuleVpnRoute(module, onToast);

  const dotTone = hasWarn
    ? 'amber'
    : eff === 'vpn' || eff === 'tor'
      ? 'accent'
      : mode === 'direct'
        ? 'muted'
        : 'emerald';

  const handleClick = (e: React.MouseEvent) => cycleMode(e);

  if (variant === 'card') {
    return (
      <button
        type="button"
        onClick={handleClick}
        disabled={busy}
        title={tooltip}
        aria-label={`VPN для ${MODULE_LABELS[module]}: ${MODE_LABEL[mode]}`}
        data-log-action={`module-vpn:${module}`}
        style={{
          background: 'var(--card-subtle-bg)',
          border: '1px solid var(--border-soft)',
          borderRadius: 6,
          padding: '5px 9px',
          display: 'flex',
          flexDirection: 'column',
          justifyContent: 'space-between',
          alignItems: 'flex-start',
          height: 52,
          minWidth: 108,
          flexShrink: 0,
          boxSizing: 'border-box',
          cursor: busy ? 'wait' : 'pointer',
          textAlign: 'left',
        }}
      >
        <span
          style={{
            display: 'inline-flex',
            alignItems: 'center',
            gap: 5,
            fontSize: 10,
            color: 'var(--text-dim)',
            whiteSpace: 'nowrap',
          }}
        >
          <span className={`status-dot ${dotTone}${busy ? ' pulse' : ''}`} />
          <span>Сеть · {MODULE_LABELS[module]}</span>
        </span>
        <span
          className="mono tnum"
          style={{ fontSize: 12, fontWeight: 600, color: colorVar, whiteSpace: 'nowrap' }}
        >
          {label}
        </span>
      </button>
    );
  }

  return (
    <button
      type="button"
      className="sb-chip clickable"
      onClick={handleClick}
      disabled={busy}
      title={tooltip}
      aria-label={`VPN для ${MODULE_LABELS[module]}: ${MODE_LABEL[mode]}`}
      data-log-action={`module-vpn:${module}`}
      style={{
        cursor: busy ? 'wait' : 'pointer',
        fontSize: compact ? 11 : undefined,
      }}
    >
      <span className={`status-dot ${dotTone}${busy ? ' pulse' : ''}`} />
      <span>Сеть:</span>
      <strong className="tnum" style={{ color: colorVar }}>
        {label}
      </strong>
    </button>
  );
};
