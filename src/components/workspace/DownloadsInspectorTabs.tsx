import React, { useCallback, useEffect, useState } from 'react';
import {
  getLegacyTvRemuxMode,
  getPreferredDlnaTv,
  parityBridge,
  setLegacyTvRemuxMode,
  setPreferredDlnaTv,
  type DlnaTvDevice,
  type StorageCategoryItem,
} from '../../api/parityBridge';
import { tauriBridge } from '../../api/tauriBridge';
import type { MediaRow } from '../../types/argus';
import type {
  DownloadBackendKind,
  DownloadSettingsConfig,
  DownloadsOnCompleteAction,
} from '../../types/modules234';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton, UiSelect, UiSwitch } from '../primitives/UiControl';

export type DlInspectorTab = 'file' | 'tv' | 'engine' | 'space';

interface DownloadsInspectorTabsProps {
  tab: DlInspectorTab;
  row: MediaRow;
  selectedFiles: Set<string>;
  onToggleFile: (f: string) => void;
  onRowAction: (actionId: string, row: MediaRow) => void;
  onPlayFile?: (row: MediaRow, fileIndex: number) => void;
  onCastToTv?: (row: MediaRow, controlUrl?: string) => void;
  downloadCfg?: DownloadSettingsConfig;
  onUpdateDownloadCfg?: (next: DownloadSettingsConfig) => void;
  lanInfo?: { lanIp: string; port: number };
  lanBridgeRunning?: boolean;
  onToggleLanBridge?: (enable: boolean) => void;
  freeDiskGb?: number;
  downloadRows?: MediaRow[];
  onOpenStorageSettings?: () => void;
  onToast: (msg: string) => void;
}

export const DownloadsInspectorTabs: React.FC<DownloadsInspectorTabsProps> = ({
  tab,
  row,
  selectedFiles,
  onToggleFile,
  onRowAction,
  onPlayFile,
  onCastToTv,
  downloadCfg,
  onUpdateDownloadCfg,
  lanInfo,
  lanBridgeRunning = false,
  onToggleLanBridge,
  freeDiskGb = 0,
  downloadRows = [],
  onOpenStorageSettings,
  onToast,
}) => {
  const [verifying, setVerifying] = useState(false);
  const [tvs, setTvs] = useState<DlnaTvDevice[]>([]);
  const [tvControlUrl, setTvControlUrl] = useState(() => getPreferredDlnaTv());
  const [legacyAlways, setLegacyAlways] = useState(() => getLegacyTvRemuxMode() === 'always');
  const [tvScanning, setTvScanning] = useState(false);
  const [castIp, setCastIp] = useState('');
  const [storageCats, setStorageCats] = useState<StorageCategoryItem[]>([]);
  const [storageLoading, setStorageLoading] = useState(false);

  const lanBase = `http://${lanInfo?.lanIp || '127.0.0.1'}:${lanInfo?.port || 8091}`;
  const isRqbitRow = row.id.startsWith('rq-');
  const isAudioRow = row.type === 'Альбом' || row.type === 'Трек';
  const progressPct = Math.max(0, Math.min(100, Math.round(row.progress)));

  const patchCfg = (patch: Partial<DownloadSettingsConfig>) => {
    if (!downloadCfg || !onUpdateDownloadCfg) return;
    onUpdateDownloadCfg({ ...downloadCfg, ...patch });
  };

  const scanStorage = useCallback(async () => {
    setStorageLoading(true);
    try {
      const cats = await parityBridge.scanStorageCategories();
      setStorageCats(cats);
    } catch (err) {
      onToast(`Ошибка сканирования диска: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setStorageLoading(false);
    }
  }, [onToast]);

  useEffect(() => {
    if (tab === 'space') {
      void scanStorage();
    }
  }, [tab, scanStorage]);

  if (tab === 'file') {
    const rowFiles = Array.isArray(row.files) ? row.files : [];
    const firstSelected = rowFiles.find((f) => selectedFiles.has(f));
    const fileIdx = firstSelected ? Math.max(1, rowFiles.indexOf(firstSelected) + 1) : 1;
    const statusTone =
      progressPct >= 100 || row.status === 'Офлайн' || row.status === 'Раздаётся'
        ? 'emerald'
        : row.status === 'Ошибка'
          ? 'rose'
          : row.status === 'Загрузка'
            ? 'accent'
            : 'default';

    return (
      <div className="z6-block" style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 6 }}>
          <UiBadge tone={statusTone}>{row.status}</UiBadge>
          <UiBadge tone={progressPct >= 100 ? 'emerald' : 'accent'}>
            {progressPct}%
          </UiBadge>
        </div>

        <UiButton
          size="xs"
          variant="primary"
          disabled={rowFiles.length === 0}
          onClick={() => {
            if (onPlayFile) onPlayFile(row, fileIdx);
            else onRowAction('act_play', row);
          }}
        >
          <ArgusIcon name="play" size={11} /> {isAudioRow ? 'Слушать файл' : 'Открыть файл'}
        </UiButton>

        <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
          {rowFiles.length === 0 && (
            <div style={{ fontSize: 10.8, color: 'var(--text-dim)', padding: '8px', borderRadius: 4, border: '1px dashed var(--border-soft)' }}>
              Список файлов пока не получен от движка.
            </div>
          )}
          {rowFiles.map((f) => {
            const checked = selectedFiles.has(f);
            return (
              <button
                key={f}
                type="button"
                onClick={() => onToggleFile(f)}
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 6,
                  width: '100%',
                  textAlign: 'left',
                  fontSize: 10.6,
                  padding: '5px 7px',
                  borderRadius: 4,
                  background: checked ? 'rgba(var(--accent-rgb), 0.12)' : 'var(--bg-input)',
                  border: `1px solid ${checked ? 'rgba(var(--accent-rgb), 0.45)' : 'var(--border-soft)'}`,
                  color: 'var(--text)',
                  cursor: 'pointer',
                }}
              >
                <ArgusIcon name={checked ? 'check-square' : 'square'} size={12} />
                <span className="mono" style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', flex: 1 }}>
                  {f}
                </span>
              </button>
            );
          })}
        </div>

        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 5 }}>
          <UiButton
            size="xs"
            disabled={verifying || !isRqbitRow}
            onClick={() => {
              if (!isRqbitRow) {
                onToast('Проверка BLAKE3 доступна для загрузок rqbit');
                return;
              }
              setVerifying(true);
              void tauriBridge
                .verifyRqbitFiles(row.id.slice(3))
                .then((msg) => onToast(msg))
                .catch((err) => onToast(`Ошибка проверки: ${err instanceof Error ? err.message : String(err)}`))
                .finally(() => setVerifying(false));
            }}
          >
            {verifying ? 'Проверка…' : 'Проверить BLAKE3'}
          </UiButton>
          <UiButton
            size="xs"
            onClick={() => onRowAction('act_seed', row)}
          >
            {row.status === 'Пауза' ? 'Продолжить' : 'Пауза / Старт'}
          </UiButton>
          <UiButton size="xs" onClick={() => onRowAction('act_copy_magnet', row)}>Magnet</UiButton>
          <UiButton size="xs" onClick={() => onRowAction('act_lan', row)}>LAN HTTP</UiButton>
          <UiButton
            size="xs"
            style={{ gridColumn: '1 / -1' }}
            onClick={() => {
              void tauriBridge
                .revealDownloadsFolder(isRqbitRow ? row.output_folder : undefined)
                .then((msg) => onToast(`Открыто: ${msg}`))
                .catch((err) => onToast(`Ошибка папки: ${err instanceof Error ? err.message : String(err)}`));
            }}
          >
            Показать в папке
          </UiButton>
        </div>

        <UiButton size="xs" onClick={() => onRowAction('act_delete_disk', row)}>
          <ArgusIcon name="trash" size={11} /> Удалить загрузку…
        </UiButton>
      </div>
    );
  }

  if (tab === 'tv') {
    const links: [string, string][] = [
      ['Lampa URL', lanBase],
      ['Плагин', `${lanBase}/lampa-sync.js`],
      ['Все M3U', `${lanBase}/all.m3u`],
      ['Офлайн M3U', `${lanBase}/offline.m3u`],
      ['MSX', `${lanBase}/msx/start.json`],
      ['DLNA XML', `${lanBase}/dlna/device.xml`],
    ];
    return (
      <div className="z6-block" style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
        <div style={{ fontSize: 11, color: 'var(--text-dim)' }}>Smart TV (DLNA / Cast / Kodi)</div>
        <div style={{ display: 'flex', gap: 5, flexWrap: 'wrap' }}>
          <UiSelect
            compact
            value={tvControlUrl}
            onChange={(v) => {
              setTvControlUrl(v);
              setPreferredDlnaTv(v, tvs.find((t) => t.control_url === v));
            }}
            style={{ flex: '1 1 130px' }}
            options={[
              {
                value: '',
                label:
                  tvs.length > 0
                    ? 'Выберите ТВ…'
                    : tvControlUrl
                      ? tvControlUrl.startsWith('cast://')
                        ? 'Сохранённый Cast'
                        : tvControlUrl.startsWith('kodi://')
                          ? 'Сохранённый Kodi'
                          : 'Сохранённый ТВ'
                      : 'Автовыбор ТВ…',
              },
              ...tvs.map((t) => ({
                value: t.control_url,
                label: `[${t.protocol === 'cast' ? 'Cast' : t.protocol === 'kodi' ? 'Kodi' : 'DLNA'}] ${t.name}${t.host_ip ? ` · ${t.host_ip}` : ''}`,
              })),
            ]}
          />
          <UiButton
            size="xs"
            disabled={tvScanning}
            onClick={() => {
              setTvScanning(true);
              void parityBridge
                .discoverAllTvs(2400)
                .then((found) => {
                  setTvs(found);
                  if (found.length > 0) {
                    setTvControlUrl(found[0].control_url);
                    setPreferredDlnaTv(found[0].control_url, found[0]);
                  }
                  onToast(found.length > 0 ? `Найдено ТВ: ${found.length}` : 'DLNA / Chromecast в сети не найдены');
                })
                .catch((err) => onToast(`Ошибка поиска ТВ: ${err instanceof Error ? err.message : String(err)}`))
                .finally(() => setTvScanning(false));
            }}
          >
            {tvScanning ? 'Поиск…' : 'Найти ТВ'}
          </UiButton>
        </div>
        <div style={{ display: 'flex', gap: 5 }}>
          <input
            type="text"
            className="argus-inp mono"
            value={castIp}
            onChange={(e) => setCastIp(e.target.value)}
            placeholder="IP[:порт] (192.168.1.x)"
            style={{ flex: 1, minWidth: 0, height: 24, fontSize: 10.6 }}
          />
          <UiButton
            size="xs"
            disabled={!castIp.trim()}
            onClick={() => {
              void parityBridge
                .probeTvByIp(castIp.trim())
                .then((dev) => {
                  setTvs((prev) => [dev, ...prev.filter((t) => t.control_url !== dev.control_url)]);
                  setTvControlUrl(dev.control_url);
                  setPreferredDlnaTv(dev.control_url, dev);
                  setCastIp('');
                  onToast(`Подключён ТВ: ${dev.name}`);
                })
                .catch((err) => onToast(`ТВ по IP: ${err instanceof Error ? err.message : String(err)}`));
            }}
          >
            + По IP
          </UiButton>
        </div>

        <UiButton
          size="xs"
          onClick={() => {
            if (onCastToTv) onCastToTv(row, tvControlUrl || undefined);
            else onToast('Трансляция на ТВ недоступна');
          }}
        >
          <ArgusIcon name="tv" size={11} /> Отправить «{row.title.slice(0, 22)}»
        </UiButton>

        <UiSwitch
          checked={lanBridgeRunning}
          onChange={(v) => {
            if (onToggleLanBridge) onToggleLanBridge(v);
            else patchCfg({ lan_bridge_enabled: v });
          }}
          label="Включить LAN-мост"
        />
        <UiSwitch
          checked={downloadCfg?.lan_bridge_expose_offline_only ?? true}
          onChange={(v) => patchCfg({ lan_bridge_expose_offline_only: v })}
          label="Показывать офлайн-файлы"
        />
        <UiSwitch
          checked={downloadCfg?.lan_bridge_auto_mark_viewed ?? true}
          onChange={(v) => patchCfg({ lan_bridge_auto_mark_viewed: v })}
          label="Синхронизация просмотренных серий"
        />
        <UiSwitch
          checked={downloadCfg?.dlna_server_enabled ?? true}
          onChange={(v) => patchCfg({ dlna_server_enabled: v })}
          label="DLNA/UPnP MediaServer (:1900)"
        />
        <UiSwitch
          checked={legacyAlways}
          onChange={(v) => {
            setLegacyAlways(v);
            setLegacyTvRemuxMode(v ? 'always' : 'auto');
            onToast(v ? 'Включена принудительная перепаковка MPEG-TS для старых Samsung/Philips' : 'Включён авто-откат на MPEG-TS для старых ТВ');
          }}
          label="Всегда MPEG-TS (старые Samsung/Philips)"
        />

        <input type="text" className="argus-inp mono" readOnly value={lanBase} style={{ fontSize: 10.6 }} />
        <div style={{ display: 'flex', gap: 5, flexWrap: 'wrap' }}>
          {links.map(([label, url]) => (
            <UiButton
              key={label}
              size="xs"
              onClick={() => {
                if (navigator.clipboard) void navigator.clipboard.writeText(url);
                onToast(`${label} скопирован: ${url}`);
              }}
            >
              {label}
            </UiButton>
          ))}
        </div>
      </div>
    );
  }

  if (tab === 'engine') {
    const cfg = downloadCfg;
    return (
      <div className="z6-block" style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
        <UiSelect
          compact
          value={cfg?.backend ?? 'rqbit'}
          onChange={(v) => patchCfg({ backend: v as DownloadBackendKind })}
          options={[
            { value: 'rqbit', label: 'librqbit (встроен.)' },
            { value: 'matrix', label: 'MatriX' },
          ]}
        />
        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 6 }}>
          <div>
            <div style={{ fontSize: 10.2, color: 'var(--text-dim)', marginBottom: 3 }}>Потоки</div>
            <UiSelect
              compact
              value={String(cfg?.parallel_downloads ?? 2)}
              onChange={(v) => patchCfg({ parallel_downloads: Number(v) || 2 })}
              options={['1', '2', '3', '4'].map((v) => ({ value: v, label: v }))}
            />
          </div>
          <div>
            <div style={{ fontSize: 10.2, color: 'var(--text-dim)', marginBottom: 3 }}>Лимит</div>
            <UiSelect
              compact
              value={String(cfg?.speed_limit_mbps ?? 0)}
              onChange={(v) => {
                const lim = Number(v) || 0;
                patchCfg({ speed_limit_mbps: lim });
              }}
              options={[
                { value: '0', label: '∞' },
                { value: '5', label: '5 МБ/с' },
                { value: '10', label: '10 МБ/с' },
                { value: '25', label: '25 МБ/с' },
              ]}
            />
          </div>
        </div>
        <UiSwitch checked={cfg?.seeding_enabled ?? false} onChange={(v) => patchCfg({ seeding_enabled: v })} label="Помогать раздаче" />
        <UiSwitch checked={cfg?.auto_pause_on_play ?? true} onChange={(v) => patchCfg({ auto_pause_on_play: v })} label="Автопауза при стриме" />
        <UiSwitch checked={cfg?.wake_lock_enabled ?? true} onChange={(v) => patchCfg({ wake_lock_enabled: v })} label="Wake Lock (не усыплять)" />
        <UiSwitch checked={cfg?.category_folders ?? true} onChange={(v) => patchCfg({ category_folders: v })} label="Сортировать по папкам категорий" />
        <UiSwitch checked={cfg?.quiet_schedule_enabled ?? false} onChange={(v) => patchCfg({ quiet_schedule_enabled: v })} label="Тихий режим днём" />
        <UiSelect
          compact
          value={cfg?.on_complete_action ?? 'nothing'}
          onChange={(v) => patchCfg({ on_complete_action: v as DownloadsOnCompleteAction })}
          options={[
            { value: 'nothing', label: 'По завершении: Ничего' },
            { value: 'stop_seeding', label: 'Остановить раздачу' },
            { value: 'sleep_pc', label: 'Перевести ПК в сон' },
          ]}
        />
        <div style={{ display: 'flex', gap: 5 }}>
          <UiButton
            size="xs"
            style={{ flex: 1 }}
            onClick={() => {
              void tauriBridge
                .revealDownloadsFolder(cfg?.custom_downloads_dir || undefined)
                .then((msg) => onToast(`Открыто: ${msg}`))
                .catch((err) => onToast(`Ошибка папки: ${err instanceof Error ? err.message : String(err)}`));
            }}
          >
            Открыть папку
          </UiButton>
          {onOpenStorageSettings && (
            <UiButton size="xs" style={{ flex: 1 }} onClick={onOpenStorageSettings}>
              Хранилище
            </UiButton>
          )}
        </div>
      </div>
    );
  }

  const totalDlGb = downloadRows.reduce((s, r) => s + (r.downloaded_gb || 0), 0);
  const totalUpGb = downloadRows.reduce((s, r) => s + (r.downloaded_gb || 0) * (r.ratio || 0), 0);
  const avgRatio = totalDlGb > 0 ? totalUpGb / totalDlGb : 0;
  const totalBytes = storageCats.reduce((s, c) => s + (c.size_bytes || 0), 0);

  return (
    <div className="z6-block" style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
      <table className="z6-kv tnum">
        <tbody>
          <tr><td>Скачано (список)</td><td className="mono">{totalDlGb.toFixed(2)} ГБ</td></tr>
          <tr><td>Отдано (список)</td><td className="mono">{totalUpGb.toFixed(2)} ГБ</td></tr>
          <tr><td>Ratio</td><td className="mono">{avgRatio.toFixed(2)}</td></tr>
          <tr><td>Свободно</td><td className="mono" style={{ color: 'var(--emerald)' }}>{freeDiskGb.toFixed(1)} ГБ</td></tr>
          <tr><td>Занято AsrX</td><td className="mono">{(totalBytes / (1024 * 1024)).toFixed(1)} МБ</td></tr>
        </tbody>
      </table>
      <div style={{ display: 'flex', gap: 5 }}>
        <UiButton size="xs" style={{ flex: 1 }} disabled={storageLoading} onClick={() => void scanStorage()}>
          {storageLoading ? 'Сканирование…' : 'Обновить'}
        </UiButton>
        {onOpenStorageSettings && (
          <UiButton size="xs" style={{ flex: 1 }} onClick={onOpenStorageSettings}>
            Все разделы
          </UiButton>
        )}
      </div>
      {storageCats.length === 0 && !storageLoading && (
        <div style={{ fontSize: 10.6, color: 'var(--text-dim)', padding: '6px 8px', border: '1px dashed var(--border-soft)', borderRadius: 4 }}>
          Данные о категориях диска доступны в Tauri v2.
        </div>
      )}
      {storageCats.map((cat) => (
        <div key={cat.id} style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6, padding: '5px 7px', border: '1px solid var(--border-soft)', borderRadius: 4, background: 'var(--bg-input)', fontSize: 10.6 }}>
          <div style={{ minWidth: 0 }}>
            <div style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{cat.label}</div>
            <div className="mono" style={{ color: 'var(--text-dim)', fontSize: 10 }}>{cat.size_text}</div>
          </div>
          {cat.cleanable ? (
            <UiButton
              size="xs"
              onClick={() => {
                void parityBridge
                  .cleanStorageCategory(cat.id)
                  .then((next) => {
                    setStorageCats(next);
                    onToast(`Очищено: ${cat.label}`);
                  })
                  .catch((err) => onToast(`Ошибка очистки: ${err instanceof Error ? err.message : String(err)}`));
              }}
            >
              Очистить
            </UiButton>
          ) : (
            <UiButton
              size="xs"
              onClick={() => {
                void tauriBridge
                  .revealDownloadsFolder()
                  .then((msg) => onToast(`Открыто: ${msg}`))
                  .catch((err) => onToast(`Ошибка папки: ${err instanceof Error ? err.message : String(err)}`));
              }}
            >
              Открыть
            </UiButton>
          )}
        </div>
      ))}
    </div>
  );
};
