import React, { useEffect, useState } from 'react';
import {
  parityBridge,
  type ModuleVpnKey,
  type ModuleVpnMode,
  type ModuleVpnStatus,
} from '../../api/parityBridge';
import { logUiAction } from '../../utils/activityLogger';
import { ArgusIcon } from '../ArgusIcon';

const MODULE_LABELS: Record<ModuleVpnKey, string> = {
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

const MODE_LABEL: Record<ModuleVpnMode, string> = {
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

export const ModuleVpnToggle: React.FC<ModuleVpnToggleProps> = ({
  module,
  compact = false,
  onToast,
}) => {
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
  const eff = status?.effective_route || (mode === 'direct' ? 'direct' : 'direct');
  const hasWarn = Boolean(status?.warning);

  const toneColor = hasWarn
    ? 'var(--amber)'
    : eff === 'vpn'
      ? 'var(--accent)'
      : eff === 'tor'
        ? 'var(--purple)'
        : mode === 'direct'
          ? 'var(--text-dim)'
          : 'var(--emerald)';

  const borderColor = hasWarn
    ? 'rgba(245,158,11,0.45)'
    : eff === 'vpn'
      ? 'rgba(34,211,238,0.42)'
      : eff === 'tor'
        ? 'rgba(167,139,250,0.45)'
        : 'var(--border)';

  const bgColor = hasWarn
    ? 'rgba(245,158,11,0.12)'
    : eff === 'vpn'
      ? 'rgba(34,211,238,0.10)'
      : eff === 'tor'
        ? 'rgba(167,139,250,0.12)'
        : 'var(--bg-input)';

  const effText = eff === 'vpn' ? 'AWG' : eff === 'tor' ? 'Tor' : 'Прямое';
  const label = compact
    ? `${MODE_LABEL[mode]}${mode === 'direct' ? '' : ` · ${effText}`}`
    : `${MODE_LABEL[mode]} · ${effText}`;

  const tooltip = [
    `${MODULE_LABELS[module]} — маршрут VPN: ${MODE_LABEL[mode]} (активно: ${effText})`,
    status?.scope_note || SCOPE_NOTES[module],
    status?.warning ? `Внимание: ${status.warning}` : '',
    'Клик: переключить Авто → VPN → Прямое',
  ]
    .filter(Boolean)
    .join('\n');

  const handleClick = (e: React.MouseEvent) => {
    e.stopPropagation();
    if (busy) return;
    const next = NEXT_MODE[mode];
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

  return (
    <button
      type="button"
      onClick={handleClick}
      disabled={busy}
      title={tooltip}
      aria-label={`VPN для ${MODULE_LABELS[module]}: ${MODE_LABEL[mode]}`}
      data-log-action={`module-vpn:${module}`}
      style={{
        display: 'inline-flex',
        alignItems: 'center',
        gap: 5,
        height: compact ? 22 : 24,
        padding: compact ? '0 7px' : '0 8px',
        borderRadius: 999,
        border: `1px solid ${borderColor}`,
        background: bgColor,
        color: toneColor,
        fontSize: compact ? 10.6 : 11,
        fontWeight: 600,
        lineHeight: 1,
        cursor: busy ? 'wait' : 'pointer',
        whiteSpace: 'nowrap',
        flexShrink: 0,
      }}
    >
      <span
        style={{
          width: 6,
          height: 6,
          borderRadius: '50%',
          background: toneColor,
          flexShrink: 0,
        }}
      />
      <ArgusIcon name={eff === 'direct' && mode === 'direct' ? 'globe' : 'shield'} size={11} />
      <span>{label}</span>
    </button>
  );
};
