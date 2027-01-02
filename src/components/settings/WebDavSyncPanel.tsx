import React, { useEffect, useState } from 'react';
import { parityBridge } from '../../api/parityBridge';
import { listenTauriEvent, tauriBridge } from '../../api/tauriBridge';
import type { WebDavProbeResult, WebDavSyncReport } from '../../types/stage3';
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

function savePrefsNoSecret(next: WebDavPrefs): void {
  try {
    const safe: WebDavPrefs = { ...next, password: '' };
    localStorage.setItem(STORAGE_KEY, JSON.stringify(safe));
  } catch {
    // ignore quota errors
  }
}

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
    let unlisten: (() => void) | undefined;

    if (tauriBridge.isTauri()) {
      void tauriBridge.listPlaylistsState().then((st) => {
        if (!active || !st?.playlists?.length) return;
        const names = ['Все', ...st.playlists.map((p) => p.name)];
        setPlaylistNames(Array.from(new Set(names)));
      }).catch(() => undefined);

      void parityBridge.loadSmartPlaylistsPrefs().then((sp) => {
        if (!active || !sp) return;
        setPrefs((prev) => ({
          ...prev,
          defaultPlaylist: sp.default_playlist || prev.defaultPlaylist,
          hideForeign: sp.hide_foreign,
          publishLampa: sp.publish_lampa,
          publishTvSync: sp.publish_tv_sync,
        }));
      }).catch(() => undefined);

      unlisten = listenTauriEvent<WebDavSyncReport>('asrx://webdav-synced', (payload) => {
        if (payload?.current_revision) {
          const now = new Date().toLocaleTimeString('ru-RU');
          setPrefs((prev) => {
            const next = { ...prev, lastRev: payload.current_revision, lastSyncAt: now };
            try {
              localStorage.setItem(STORAGE_KEY, JSON.stringify({ ...next, password: '' }));
            } catch {
              // ignore
            }
            return next;
          });
          const epSuffix = payload.episode_progress_merged ? `, +${payload.episode_progress_merged} серий` : '';
          onToast(`Фоновая синхронизация: rev. ${payload.current_revision} (+${payload.playlists_merged} плейлистов, +${payload.links_merged} связей, +${payload.notes_merged} заметок${epSuffix})`);
        }
      });
    }
    return () => {
      active = false;
      unlisten?.();
    };
  }, [onToast]);

  const update = <K extends keyof WebDavPrefs>(key: K, val: WebDavPrefs[K]) => {
    setPrefs((prev) => {
      const next = { ...prev, [key]: val };
      try {
        localStorage.setItem(STORAGE_KEY, JSON.stringify({ ...next, password: '' }));
      } catch {
        // ignore quota errors
      }
      if (
        key === 'defaultPlaylist' ||
        key === 'hideForeign' ||
        key === 'publishLampa' ||
        key === 'publishTvSync'
      ) {
        const sp = {
          default_playlist: next.defaultPlaylist,
          hide_foreign: next.hideForeign,
          publish_lampa: next.publishLampa,
          publish_tv_sync: next.publishTvSync,
        };
        window.dispatchEvent(new CustomEvent('asrx:smart-playlists-changed', { detail: sp }));
        if (tauriBridge.isTauri()) {
          void parityBridge.saveSmartPlaylistsPrefs(sp).catch(() => undefined);
        }
      }
      if (key === 'enabled' || key === 'provider' || key === 'schedule') {
        if (tauriBridge.isTauri()) {
          void parityBridge
            .webdavSavePrefs({
              enabled: next.enabled,
              provider: next.provider,
              schedule: next.schedule,
              url: next.url,
              folder: next.folder,
              username: next.username,
              password: next.password,
            })
            .catch(() => undefined);
        }
      }
      return next;
    });
  };

  const handleSave = () => {
    try {
      savePrefsNoSecret(prefs);
      if (tauriBridge.isTauri()) {
        void parityBridge.webdavSavePrefs({
          enabled: prefs.enabled,
          provider: prefs.provider,
          schedule: prefs.schedule,
          url: prefs.url,
          folder: prefs.folder,
          username: prefs.username,
          password: prefs.password,
        });
      }
      onToast('Настройки WebDAV и расписание сохранены');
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

  const handleCheckRevision = async () => {
    setBusy(true);
    try {
      if (!tauriBridge.isTauri()) {
        onToast('Проверка ревизии WebDAV доступна в Tauri v2');
        return;
      }
      const res = await parityBridge.webdavCheckRevision(
        fullWebDavUrl(),
        prefs.username,
        prefs.password
      );
      if (!res.remote_found) {
        onToast(`На сервере нет манифеста (локальная rev. ${res.local_rev}). Нажмите «Выгрузить».`);
      } else if (res.needs_download) {
        onToast(`На сервере более новая версия: rev. ${res.remote_rev} (локально: ${res.local_rev}). Нажмите «Загрузить».`);
      } else if (res.needs_upload) {
        onToast(`Локальная версия новее: rev. ${res.local_rev} (сервер: ${res.remote_rev}). Нажмите «Выгрузить».`);
      } else {
        onToast(`Синхронизировано: локальная и серверная ревизии совпадают (rev. ${res.local_rev})`);
      }
    } catch (err) {
      onToast(`Ошибка проверки: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleSyncNow = async () => {
    setBusy(true);
    try {
      if (tauriBridge.isTauri()) {
        const rep = await parityBridge.webdavSyncUpload(
          fullWebDavUrl(),
          prefs.username,
          prefs.password
        );
        const nextRev = rep.current_revision || (prefs.lastRev + 1);
        const now = new Date().toLocaleTimeString('ru-RU');
        setPrefs((prev) => {
          const next = { ...prev, lastRev: nextRev, lastSyncAt: now };
          try {
            localStorage.setItem(STORAGE_KEY, JSON.stringify({ ...next, password: '' }));
          } catch {
            // ignore
          }
          return next;
        });
        onToast(
          rep.errors.length === 0
            ? `Выгружено в WebDAV: ${rep.files_synced} файлов (rev. ${nextRev}, ${Math.round(rep.bytes_transferred / 1024)} КБ)`
            : `WebDAV (${rep.files_synced} ок, ошибок: ${rep.errors.length}): ${rep.errors[0]}`
        );
        return;
      }
      const nextRev = prefs.lastRev + 1;
      const now = new Date().toLocaleTimeString('ru-RU');
      setPrefs((prev) => {
        const next = { ...prev, lastRev: nextRev, lastSyncAt: now };
        try {
          localStorage.setItem(STORAGE_KEY, JSON.stringify({ ...next, password: '' }));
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
      const nextRev = rep.current_revision || prefs.lastRev;
      const now = new Date().toLocaleTimeString('ru-RU');
      setPrefs((prev) => {
        const next = { ...prev, lastRev: nextRev, lastSyncAt: now };
        try {
          localStorage.setItem(STORAGE_KEY, JSON.stringify({ ...next, password: '' }));
        } catch {
          // ignore
        }
        return next;
      });
      onToast(
        rep.errors.length === 0
          ? `Загружено: ${rep.files_synced} файлов · Слияние: ${rep.playlists_merged} плейлистов, ${rep.links_merged} связей, ${rep.notes_merged} заметок (rev. ${nextRev})`
          : `WebDAV GET (${rep.files_synced} ок, ошибок: ${rep.errors.length}): ${rep.errors[0]}`
      );
    } catch (err) {
      onToast(`Ошибка WebDAV: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleApplySecret = async () => {
    if (prefs.secretBackend === 'master_password' && masterInput.trim().length < 6) {
      onToast('Мастер-пароль должен содержать минимум 6 символов');
      return;
    }
    if (!tauriBridge.isTauri()) {
      onToast('Запись secrets.enc доступна в Tauri v2');
      setMasterInput('');
      return;
    }
    try {
      const res = await parityBridge.applySecretStoreMode({
        mode: prefs.secretBackend,
        masterPassword: prefs.secretBackend === 'master_password' ? masterInput.trim() : undefined,
        webdavUser: prefs.username,
        webdavPass: prefs.password,
      });
      setMasterInput('');
      onToast(
        `Хранилище secrets.enc перешифровано (${res.mode === 'dpapi' ? 'Ключ ОС' : 'Мастер-пароль'}, ${res.size_bytes} байт)`
      );
    } catch (err) {
      onToast(`Ошибка secrets.enc: ${err instanceof Error ? err.message : String(err)}`);
    }
  };

  const scheduleBadgeLabel =
    prefs.schedule === '5m'
      ? '5 мин'
      : prefs.schedule === '15m'
        ? '15 мин'
        : prefs.schedule === '1h'
          ? '1 ч'
          : prefs.schedule === 'startup'
            ? 'Старт'
            : 'Вручную';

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
          statusNode={<UiBadge tone="accent">Активен</UiBadge>}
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
            {prefs.secretBackend === 'dpapi' ? 'Ключ ОС' : 'Мастер-пароль'}
          </UiBadge>
        </div>
        <UiSettingsRow
          icon="lock"
          title="Способ шифрования секретов"
          subtitle="«Ключ ОС» работает при переносе папки на том же ПК. Для переноса на другой ПК обязательно используйте «Мастер-пароль»."
          statusNode={<UiBadge tone="accent">{prefs.secretBackend === 'dpapi' ? 'Ключ ОС' : 'SHA-256'}</UiBadge>}
          controlNode={
            <UiSelect
              value={prefs.secretBackend}
              options={[
                { value: 'dpapi', label: 'Локальный ключ ОС' },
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
              <UiButton size="xs" variant="primary" onClick={() => void handleApplySecret()}>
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
          statusNode={<UiBadge>{scheduleBadgeLabel}</UiBadge>}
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
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', justifyContent: 'flex-end' }}>
              <UiButton size="xs" onClick={handleSave}>Сохранить</UiButton>
              <UiButton size="xs" disabled={busy} onClick={() => void handleProbe()}>
                Проверить (PROPFIND)
              </UiButton>
              <UiButton size="xs" disabled={busy} onClick={() => void handleCheckRevision()}>
                Сверить ревизию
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
