import React, { useEffect, useState } from 'react';
import { tauriBridge } from '../../api/tauriBridge';
import type { RunningSidecarInfo, SidecarInfo } from '../../types/stage3';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton } from '../primitives/UiControl';
import { UiSettingsRow } from '../primitives/UiSettingsRow';

interface SidecarHubPanelProps {
  onToast: (msg: string) => void;
}

const MANAGEABLE_SIDECARS = new Set([
  'matrix',
  'rqbit',
  'aria2c',
  'tor',
  'amnezia_box',
  'asrx_p2p',
]);

const SIDECAR_UPDATE_URLS: Record<string, string> = {
  matrix: 'https://github.com/YouROK/TorrServer/releases/latest',
  mpv: 'https://github.com/shinchiro/mpv-winbuild-cmake/releases/latest',
  rqbit: 'https://github.com/ikatson/rqbit/releases/latest',
  aria2c: 'https://github.com/aria2/aria2/releases/latest',
  tor: 'https://www.torproject.org/download/tor/',
  lyrebird: 'https://www.torproject.org/download/tor/',
  amnezia_box: 'https://github.com/amnezia-vpn/amnezia-box/releases',
  ffmpeg: 'https://www.gyan.dev/ffmpeg/builds/',
  yt_dlp: 'https://github.com/yt-dlp/yt-dlp/releases/latest',
  ytdlp: 'https://github.com/yt-dlp/yt-dlp/releases/latest',
  gallerydl: 'https://github.com/mikf/gallery-dl/releases/latest',
  asrx_p2p: 'https://github.com/sasha89sp/TorrServerUI/releases/tag/asrx-p2p-latest',
};

const SIDECAR_ICONS: Record<string, string> = {
  matrix: 'bolt',
  mpv: 'play',
  rqbit: 'download',
  aria2c: 'download',
  tor: 'shield',
  lyrebird: 'shield',
  amnezia_box: 'globe',
  ffmpeg: 'film',
  yt_dlp: 'music',
  ytdlp: 'music',
  gallerydl: 'layers',
  asrx_p2p: 'users',
};

export const SidecarHubPanel: React.FC<SidecarHubPanelProps> = ({ onToast }) => {
  const [items, setItems] = useState<SidecarInfo[]>([]);
  const [running, setRunning] = useState<Map<string, RunningSidecarInfo>>(new Map());
  const [loading, setLoading] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);

  const load = async () => {
    setLoading(true);
    try {
      const [list, active] = await Promise.all([
        tauriBridge.inspectSidecars(),
        tauriBridge.getRunningSidecars(),
      ]);
      setItems(list);
      setRunning(new Map(active.map((r) => [r.id, r])));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void load();
  }, []);

  const handleToggle = async (item: SidecarInfo) => {
    const isRunning = running.has(item.id);
    setBusyId(item.id);
    try {
      if (isRunning) {
        await tauriBridge.stopSidecar(item.id);
        onToast(`${item.label} остановлен`);
      } else {
        const info = await tauriBridge.startSidecar(item.id);
        onToast(`${item.label} запущен (PID ${info.pid})`);
      }
      const active = await tauriBridge.getRunningSidecars();
      setRunning(new Map(active.map((r) => [r.id, r])));
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyId(null);
    }
  };

  const handleOpenUpdate = async (item: SidecarInfo) => {
    const url = SIDECAR_UPDATE_URLS[item.id] || 'https://github.com/sasha89sp/TorrServerUI/releases';
    try {
      await tauriBridge.openExternalUrl(url);
      onToast(`Открыта страница релизов: ${item.label}`);
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    }
  };

  const foundCount = items.filter((s) => s.found).length;
  const runningCount = running.size;

  return (
    <section className="set-group">
      <div className="set-group-head">
        <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <ArgusIcon name="layers" size={14} />
          Sidecar Hub ({foundCount}/{items.length} готово · {runningCount} активно)
        </span>
        <UiButton
          size="xs"
          onClick={() => {
            void load();
            onToast('Проверка внешних бинарников и процессов выполнена');
          }}
        >
          {loading ? 'Сканирование…' : 'Пересканировать'}
        </UiButton>
      </div>

      {items.map((s) => {
        const proc = running.get(s.id);
        const canManage = MANAGEABLE_SIDECARS.has(s.id);
        const isBusy = busyId === s.id;
        const sizeLabel = s.size_mb > 0 ? `${s.size_mb.toFixed(1)} MB` : '—';
        const subText = `${s.binary_name} · ${s.source} · ${sizeLabel}${s.path ? ` · ${s.path}` : ''}`;

        return (
          <UiSettingsRow
            key={s.id}
            icon={SIDECAR_ICONS[s.id] || 'hard-drive'}
            title={s.label}
            subtitle={subText}
            statusNode={
              proc ? (
                <UiBadge tone="accent">
                  <span className="mono tnum">PID {proc.pid}</span>
                </UiBadge>
              ) : (
                <UiBadge tone={s.found ? 'emerald' : 'amber'}>
                  {s.found ? 'Готов' : 'Нет'}
                </UiBadge>
              )
            }
            controlNode={
              <div style={{ display: 'inline-flex', gap: 5, alignItems: 'center', flexWrap: 'nowrap' }}>
                {canManage ? (
                  <UiButton
                    size="xs"
                    variant={proc ? 'default' : 'accent'}
                    disabled={isBusy || (!proc && !s.found)}
                    onClick={() => void handleToggle(s)}
                    style={{ minWidth: 56 }}
                  >
                    {isBusy ? '…' : proc ? 'Стоп' : 'Запуск'}
                  </UiButton>
                ) : (
                  <span style={{ fontSize: 10.6, color: 'var(--text-dim)', minWidth: 56, textAlign: 'center' }}>
                    по зап.
                  </span>
                )}
                <UiButton size="xs" onClick={() => void handleOpenUpdate(s)} title="Открыть релизы модуля">
                  Обн.
                </UiButton>
                <UiButton
                  size="xs"
                  onClick={async () => onToast(`Замените ${s.binary_name} из резервной копии (${await tauriBridge.revealUserDataFolder()})`)}
                  title="Открыть папку для отката/замены"
                >
                  <ArgusIcon name="folder" size={12} />
                </UiButton>
              </div>
            }
          />
        );
      })}
    </section>
  );
};
