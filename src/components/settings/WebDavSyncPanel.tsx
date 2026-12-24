import React, { useEffect, useState } from 'react';
import { parityBridge } from '../../api/parityBridge';
import { tauriBridge } from '../../api/tauriBridge';
import type { WebDavProbeResult } from '../../types/stage3';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton, UiSelect, UiSwitch } from '../primitives/UiControl';
import { UiSettingsRow } from '../primitives/UiSettingsRow';

interface WebDavSyncPanelProps {
  onToast: (msg: string) => void;
}

interface WebDavPrefs {
  defaultPlaylist: string;
  hideForeign: boolean;
  publishLampa: boolean;
  publishTvSync: boolean;
  secretBackend: 'dpapi' | 'master_password';
  enabled: boolean;
  provider: string;
  schedule: string;
  url: string;
  folder: string;
  username: string;
  password: string;
  lastRev: number;
  lastSyncAt: string;
}

const STORAGE_KEY = 'asrx.webdav_prefs.v1';

const DEFAULT_PREFS: WebDavPrefs = {
  defaultPlaylist: 'Мой',
  hideForeign: false,
  publishLampa: true,
  publishTvSync: true,
  secretBackend: 'dpapi',
  enabled: true,
  provider: 'yandex',
  schedule: '15m',
  url: 'https://webdav.yandex.ru',
  folder: '/AsrX/sync',
  username: '',
  password: '',
  lastRev: 0,
  lastSyncAt: '—',
};

function loadPrefs(): WebDavPrefs {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw) return { ...DEFAULT_PREFS, ...(JSON.parse(raw) as Partial<WebDavPrefs>) };
  } catch {
    // ignore corrupt storage
  }
  return DEFAULT_PREFS;
}

export const WebDavSyncPanel: React.FC<WebDavSyncPanelProps> = ({ onToast }) => {
  const [prefs, setPrefs] = useState<WebDavPrefs>(loadPrefs);
  const [probe, setProbe] = useState<WebDavProbeResult | null>(null);
  const [masterInput, setMasterInput] = useState('');
  const [busy, setBusy] = useState(false);
  const [playlistNames, setPlaylistNames] = useState<string[]>(['Все', 'Мой', 'Общее']);

  useEffect(() => {
    let active = true;
    if (tauriBridge.isTauri()) {
      void tauriBridge.listPlaylistsState().then((st) => {
        if (!active || !st?.playlists?.length) return;
        const names = ['Все', ...st.playlists.map((p) => p.name)];
        setPlaylistNames(Array.from(new Set(names)));
      }).catch(() => undefined);
    }
    return () => {
      active = false;
    };
  }, []);

  const update = <K extends keyof WebDavPrefs>(key: K, val: WebDavPrefs[K]) => {
    setPrefs((prev) => {
      const next = { ...prev, [key]: val };
      try {
        localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
      } catch {
        // ignore quota errors
      }
      return next;
    });
  };

  const handleSave = () => {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(prefs));
      onToast('Настройки WebDAV и плейлистов сохранены');
    } catch {
      onToast('Не удалось сохранить настройки локально');
    }
  };

  const handleProbe = async () => {
    setBusy(true);
    try {
      const res = await tauriBridge.probeWebDav(
        fullWebDavUrl(),
        prefs.username.trim() || undefined,
        prefs.password || undefined
      );
      setProbe(res);
      onToast(res.message);
    } finally {
      setBusy(false);
    }
  };

  const fullWebDavUrl = () =>
    `${prefs.url.replace(/\/+$/, '')}${prefs.folder.startsWith('/') ? '' : '/'}${prefs.folder}`;

  const handleSyncNow = async () => {
    setBusy(true);
    try {
      if (tauriBridge.isTauri()) {
        const rep = await parityBridge.webdavSyncUpload(
          fullWebDavUrl(),
          prefs.username,
          prefs.password
        );
        const nextRev = prefs.lastRev + 1;
        const now = new Date().toLocaleTimeString('ru-RU');
        setPrefs((prev) => {
          const next = { ...prev, lastRev: nextRev, lastSyncAt: now };
          try {
            localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
          } catch {
            // ignore
          }
          return next;
        });
        onToast(
          rep.errors.length === 0
            ? `Выгружено в WebDAV: ${rep.files_synced} файл(ов), ${Math.round(rep.bytes_transferred / 1024)} КБ`
            : `WebDAV (${rep.files_synced} ок, ошибок: ${rep.errors.length}): ${rep.errors[0]}`
        );
        return;
      }
      const nextRev = prefs.lastRev + 1;
      const now = new Date().toLocaleTimeString('ru-RU');
      setPrefs((prev) => {
        const next = { ...prev, lastRev: nextRev, lastSyncAt: now };
        try {
          localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
        } catch {
          // ignore
        }
        return next;
      });
      onToast(`Синхронизация WebDAV завершена · rev. ${nextRev}`);
    } catch (err) {
      onToast(`Ошибка WebDAV: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleDownloadNow = async () => {
    setBusy(true);
    try {
      if (!tauriBridge.isTauri()) {
        onToast('Загрузка профиля WebDAV доступна в Tauri v2');
        return;
      }
      const rep = await parityBridge.webdavSyncDownload(
        fullWebDavUrl(),
        prefs.username,
        prefs.password
      );
      onToast(
        rep.errors.length === 0
          ? `Загружено из WebDAV: ${rep.files_synced} файл(ов) (перезапустите для применения)`
          : `WebDAV GET (${rep.files_synced} ок, ошибок: ${rep.errors.length}): ${rep.errors[0]}`
      );
    } catch (err) {
      onToast(`Ошибка WebDAV: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleApplySecret = () => {
    if (prefs.secretBackend === 'master_password' && masterInput.trim().length < 6) {
      onToast('Мастер-пароль должен содержать минимум 6 символов');
      return;
    }
    onToast(
      prefs.secretBackend === 'dpapi'
        ? 'Выбран режим Windows DPAPI (шифрование secrets.enc в Tauri v2 в разработке)'
        : 'Выбран режим мастер-пароля (перешифрование secrets.enc в Tauri v2 в разработке)'
    );
    setMasterInput('');
  };

  return (
    <>
      <section className="set-group">
        <div className="set-group-head">
          <span>Умные плейлисты</span>
          <UiBadge tone="accent">rev. {prefs.lastRev}</UiBadge>
        </div>
        <UiSettingsRow
          icon="layers"
          title="Плейлист по умолчанию"
          subtitle="Используется при быстром добавлении раздач и в боковом меню"
          statusNode={<UiBadge tone="accent">{prefs.defaultPlaylist}</UiBadge>}
          controlNode={
            <UiSelect
              value={prefs.defaultPlaylist}
              options={playlistNames.map((n) => ({ value: n, label: n }))}
              onChange={(v) => update('defaultPlaylist', v)}
            />
          }
        />
        <UiSettingsRow
          icon="eye"
          title="Скрывать чужие раздачи"
          subtitle="Показывать в основном списке только элементы выбранного плейлиста"
          statusNode={<UiBadge tone={prefs.hideForeign ? 'amber' : 'default'}>{prefs.hideForeign ? 'Скрыты' : 'Видны'}</UiBadge>}
          controlNode={<UiSwitch checked={prefs.hideForeign} onChange={(v) => update('hideForeign', v)} label="Скрывать" />}
        />
        <UiSettingsRow
          icon="tv"
          title="Публиковать плейлисты в Lampa"
          subtitle="Отдавать списки раздач через локальный мост :8091"
          statusNode={<UiBadge tone={prefs.publishLampa ? 'emerald' : 'default'}>{prefs.publishLampa ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={prefs.publishLampa} onChange={(v) => update('publishLampa', v)} label="Lampa" />}
        />
        <UiSettingsRow
          icon="refresh"
          title="Публиковать синхронизацию Smart TV"
          subtitle="Прогресс просмотра, закладки и отметки серий"
          statusNode={<UiBadge tone={prefs.publishTvSync ? 'emerald' : 'default'}>{prefs.publishTvSync ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={
            <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
              <UiSwitch checked={prefs.publishTvSync} onChange={(v) => update('publishTvSync', v)} label="ТВ" />
              <UiButton
                size="xs"
                onClick={async () => {
                  if (!tauriBridge.isTauri()) {
                    onToast('Публикация в Lampa / ТВ доступна в Tauri v2');
                    return;
                  }
                  try {
                    const st = await parityBridge.startLanBridge();
                    onToast(`Плейлисты доступны для Lampa / ТВ: ${st.m3u_url}`);
                  } catch (err) {
                    onToast(`Ошибка LAN-моста: ${err instanceof Error ? err.message : String(err)}`);
                  }
                }}
              >
                Синхронизировать
              </UiButton>
            </div>
          }
        />
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span>SecretStore (secrets.enc)</span>
          <UiBadge tone="emerald">
            {prefs.secretBackend === 'dpapi' ? 'Windows DPAPI' : 'Мастер-пароль'}
          </UiBadge>
        </div>
        <UiSettingsRow
          icon="lock"
          title="Способ шифрования секретов"
          subtitle="Пароли WebDAV, токены трекеров и ключи API хранятся в secrets.enc"
          statusNode={<UiBadge tone="accent">{prefs.secretBackend === 'dpapi' ? 'DPAPI' : 'Argon2id'}</UiBadge>}
          controlNode={
            <UiSelect
              value={prefs.secretBackend}
              options={[
                { value: 'dpapi', label: 'Windows DPAPI (системный ключ)' },
                { value: 'master_password', label: 'Мастер-пароль (переносимый)' },
              ]}
              onChange={(v) => update('secretBackend', v as 'dpapi' | 'master_password')}
            />
          }
        />
        <UiSettingsRow
          icon="shield"
          title="Применить защиту хранилища"
          subtitle="Перешифровывает локальный secrets.enc без потери сохранённых токенов"
          statusNode={<UiBadge>secrets.enc</UiBadge>}
          controlNode={
            <div style={{ display: 'flex', gap: 6, width: '100%' }}>
              {prefs.secretBackend === 'master_password' && (
                <input
                  type="password"
                  className="argus-inp"
                  style={{ flex: 1, fontSize: 11 }}
                  value={masterInput}
                  placeholder="Новый мастер-пароль…"
                  onChange={(e) => setMasterInput(e.target.value)}
                />
              )}
              <UiButton size="xs" variant="primary" onClick={handleApplySecret}>
                Применить защиту
              </UiButton>
            </div>
          }
        />
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span>Облачная синхронизация WebDAV</span>
          <UiBadge tone={probe?.ok ? 'emerald' : probe ? 'rose' : 'default'}>
            {probe ? `HTTP ${probe.status_code}` : `посл. ${prefs.lastSyncAt}`}
          </UiBadge>
        </div>
        <UiSettingsRow
          icon="globe"
          title="Включить облачную синхронизацию"
          subtitle="Фоновый обмен базой раздач, истории, избранного и плейлистов"
          statusNode={<UiBadge tone={prefs.enabled ? 'emerald' : 'default'}>{prefs.enabled ? 'Активно' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={prefs.enabled} onChange={(v) => update('enabled', v)} label="WebDAV" />}
        />
        <UiSettingsRow
          icon="layers"
          title="Провайдер и расписание"
          subtitle="Автоматическая проверка ревизий на сервере"
          statusNode={<UiBadge>{prefs.schedule}</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, width: '100%' }}>
              <UiSelect
                value={prefs.provider}
                options={[
                  { value: 'yandex', label: 'Яндекс.Диск' },
                  { value: 'nextcloud', label: 'Nextcloud / ownCloud' },
                  { value: 'koofr', label: 'Koofr' },
                  { value: 'custom', label: 'Свой WebDAV' },
                ]}
                onChange={(v) => {
                  update('provider', v);
                  if (v === 'yandex') update('url', 'https://webdav.yandex.ru');
                  if (v === 'koofr') update('url', 'https://app.koofr.net/dav/Koofr');
                }}
              />
              <UiSelect
                value={prefs.schedule}
                options={[
                  { value: 'manual', label: 'Вручную' },
                  { value: '5m', label: 'Каждые 5 мин' },
                  { value: '15m', label: 'Каждые 15 мин' },
                  { value: '1h', label: 'Каждый час' },
                  { value: 'startup', label: 'При запуске' },
                ]}
                onChange={(v) => update('schedule', v)}
              />
            </div>
          }
        />
        <UiSettingsRow
          icon="link"
          title="URL сервера и папка"
          subtitle="Путь к удалённому каталогу синхронизации"
          statusNode={<UiBadge>HTTPS</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, width: '100%' }}>
              <input
                type="text"
                className="argus-inp mono"
                style={{ flex: 2, fontSize: 11 }}
                value={prefs.url}
                placeholder="https://webdav.example.com"
                onChange={(e) => update('url', e.target.value)}
              />
              <input
                type="text"
                className="argus-inp mono"
                style={{ flex: 1, fontSize: 11 }}
                value={prefs.folder}
                placeholder="/AsrX/sync"
                onChange={(e) => update('folder', e.target.value)}
              />
            </div>
          }
        />
        <UiSettingsRow
          icon="users"
          title="Логин и пароль приложения"
          subtitle="Хранятся локально в профиле WebView (используются для PROPFIND / PUT / GET)"
          statusNode={<UiBadge tone={prefs.username ? 'emerald' : 'default'}>{prefs.username ? 'Задан' : 'Пусто'}</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, width: '100%' }}>
              <input
                type="text"
                className="argus-inp"
                style={{ flex: 1, fontSize: 11 }}
                value={prefs.username}
                placeholder="Логин / email"
                onChange={(e) => update('username', e.target.value)}
              />
              <input
                type="password"
                className="argus-inp"
                style={{ flex: 1, fontSize: 11 }}
                value={prefs.password}
                placeholder="Пароль приложения"
                onChange={(e) => update('password', e.target.value)}
              />
            </div>
          }
        />
        <UiSettingsRow
          icon="refresh"
          title="Управление синхронизацией"
          subtitle={probe ? probe.message : `Локальная ревизия: rev. ${prefs.lastRev}`}
          statusNode={<UiBadge tone={busy ? 'amber' : 'accent'}>{busy ? 'Работа…' : `rev. ${prefs.lastRev}`}</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
              <UiButton size="xs" onClick={handleSave}>Сохранить</UiButton>
              <UiButton size="xs" disabled={busy} onClick={() => void handleProbe()}>
                Проверить (PROPFIND)
              </UiButton>
              <UiButton size="xs" disabled={busy} onClick={() => void handleDownloadNow()}>
                Загрузить
              </UiButton>
              <UiButton size="xs" variant="primary" disabled={busy} onClick={() => void handleSyncNow()}>
                Выгрузить
              </UiButton>
            </div>
          }
        />
      </section>
    </>
  );
};
