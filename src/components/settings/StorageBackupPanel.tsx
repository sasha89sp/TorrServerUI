import React, { useEffect, useRef, useState } from 'react';
import { metadataBridge } from '../../api/metadataBridge';
import { parityBridge } from '../../api/parityBridge';
import { invokeTauri, tauriBridge } from '../../api/tauriBridge';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton, UiSelect, UiSwitch } from '../primitives/UiControl';
import { UiSettingsRow } from '../primitives/UiSettingsRow';

interface StorageBackupPanelProps {
  userdataPath: string;
  onToast: (msg: string) => void;
}

interface DiskCategory {
  id: string;
  title: string;
  path: string;
  sizeMb: number;
  actionLabel: string;
  tone: 'default' | 'accent' | 'amber' | 'emerald';
}

const INITIAL_CATEGORIES: DiskCategory[] = [
  { id: 'video', title: 'Фильмы и сериалы (Офлайн)', path: 'UserData/Downloads/Video', sizeMb: 18420, actionLabel: 'Удалить просмотренные', tone: 'accent' },
  { id: 'music', title: 'Музыка и офлайн-кэш', path: 'UserData/Downloads/Music', sizeMb: 1240, actionLabel: 'Открыть папку', tone: 'emerald' },
  { id: 'cache', title: 'Временный кэш и бэкапы', path: 'UserData/Cache', sizeMb: 412, actionLabel: 'Очистить кэш', tone: 'amber' },
  { id: 'chat_db', title: 'P2P-чаты (chat.db + WAL)', path: 'UserData/p2p/chat.db', sizeMb: 2.4, actionLabel: 'Сжать WAL', tone: 'default' },
  { id: 'p2p_blobs', title: 'Кэш вложений P2P (blobs)', path: 'UserData/p2p/blobs', sizeMb: 78.6, actionLabel: 'Очистить кэш P2P', tone: 'amber' },
];

function fmtSize(mb: number): string {
  if (mb >= 1024) return `${(mb / 1024).toFixed(2)} ГБ`;
  if (mb >= 1) return `${mb.toFixed(1)} МБ`;
  return `${Math.round(mb * 1024)} КБ`;
}

const STORAGE_PREFS_KEY = 'asrx.storage_backup_prefs.v1';

export const StorageBackupPanel: React.FC<StorageBackupPanelProps> = ({ userdataPath, onToast }) => {
  const [categories, setCategories] = useState<DiskCategory[]>(INITIAL_CATEGORIES);
  const [backupSchedule, setBackupSchedule] = useState(() => {
    try {
      const raw = localStorage.getItem(STORAGE_PREFS_KEY);
      if (raw) return (JSON.parse(raw) as { schedule?: string }).schedule || 'daily';
    } catch { /* ignore */ }
    return 'daily';
  });
  const [includeSecrets, setIncludeSecrets] = useState(() => {
    try {
      const raw = localStorage.getItem(STORAGE_PREFS_KEY);
      if (raw) return (JSON.parse(raw) as { includeSecrets?: boolean }).includeSecrets ?? true;
    } catch { /* ignore */ }
    return true;
  });
  const [snapshots, setSnapshots] = useState<Array<{ id: string; label: string; sizeKb: number }>>([]);
  const importInputRef = useRef<HTMLInputElement | null>(null);

  const handleExportJson = async () => {
    try {
      const [design, layout, settings, tableTabs, headerCfg] = await Promise.all([
        invokeTauri<unknown>('load_design_config').catch(() => null),
        invokeTauri<unknown>('load_layout_config').catch(() => null),
        invokeTauri<unknown>('load_settings_split').catch(() => null),
        invokeTauri<unknown>('load_table_tabs').catch(() => null),
        invokeTauri<unknown>('load_header_config').catch(() => null),
      ]);
      const bundle = {
        format: 'asrx-profile-bundle-v1',
        exported_at: new Date().toISOString(),
        design,
        layout,
        settings,
        table_v2_tabs: tableTabs,
        header_config: headerCfg,
      };
      const blob = new Blob([JSON.stringify(bundle, null, 2)], { type: 'application/json' });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `asrx_profile_${new Date().toISOString().slice(0, 10)}.json`;
      a.click();
      URL.revokeObjectURL(url);
      onToast('JSON-профиль сохранён (asrx_profile_*.json)');
    } catch (err) {
      onToast(`Ошибка экспорта JSON: ${err instanceof Error ? err.message : String(err)}`);
    }
  };

  const handleImportFile = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (!file) return;
    try {
      const parsed = JSON.parse(await file.text()) as Record<string, unknown>;
      let restored = 0;
      if (parsed.design && typeof parsed.design === 'object') {
        await invokeTauri('save_design_config', { design: parsed.design });
        restored++;
      }
      if (parsed.layout && typeof parsed.layout === 'object') {
        await invokeTauri('save_layout_config', { layout: parsed.layout });
        restored++;
      }
      if (parsed.settings && typeof parsed.settings === 'object') {
        await invokeTauri('save_settings_split', { settings: parsed.settings });
        restored++;
      }
      if (parsed.table_v2_tabs && typeof parsed.table_v2_tabs === 'object') {
        await invokeTauri('save_table_tabs', { store: parsed.table_v2_tabs });
        restored++;
      }
      if (parsed.header_config && typeof parsed.header_config === 'object') {
        await invokeTauri('save_header_config', { config: parsed.header_config });
        restored++;
      }
      onToast(
        restored > 0
          ? `Импортировано секций: ${restored} — перезапустите AsrX для применения`
          : 'Файл не содержит знакомых секций профиля AsrX'
      );
    } catch (err) {
      onToast(`Ошибка импорта: ${err instanceof Error ? err.message : String(err)}`);
    }
  };

  const scheduleLabel =
    backupSchedule === 'weekly'
      ? 'Раз в неделю'
      : backupSchedule === 'exit'
        ? 'При закрытии'
        : backupSchedule === 'off'
          ? 'Выкл'
          : 'Ежедневно';

  useEffect(() => {
    try {
      localStorage.setItem(STORAGE_PREFS_KEY, JSON.stringify({ schedule: backupSchedule, includeSecrets }));
    } catch { /* ignore */ }
  }, [backupSchedule, includeSecrets]);

  const refreshSnapshots = async () => {
    try {
      const list = await tauriBridge.listProfileSnapshotsMeta();
      setSnapshots(
        list.map((s) => ({
          id: s.id,
          label: s.label,
          sizeKb: Math.max(1, Math.round(s.size_bytes / 1024)),
        }))
      );
    } catch {
      // keep existing state on read error
    }
  };

  const refreshRealStorage = async (showToast = false) => {
    if (!tauriBridge.isTauri()) {
      if (showToast) onToast('Статистика занятого места пересчитана (preview)');
      return;
    }
    try {
      const items = await parityBridge.scanStorageCategories();
      if (items.length > 0) {
        setCategories(
          items.map((it) => ({
            id: it.id,
            title: it.label,
            path: it.path,
            sizeMb: it.size_bytes / (1024 * 1024),
            actionLabel: it.cleanable ? 'Очистить' : 'Открыть папку',
            tone:
              it.id === 'downloads'
                ? 'accent'
                : it.id === 'music'
                  ? 'emerald'
                  : it.cleanable
                    ? 'amber'
                    : 'default',
          }))
        );
      }
      if (showToast) onToast('Реальная статистика диска обновлена');
    } catch (err) {
      if (showToast) onToast(`Ошибка сканирования: ${err instanceof Error ? err.message : String(err)}`);
    }
  };

  useEffect(() => {
    void refreshRealStorage(false);
    void refreshSnapshots();
  }, []);

  const totalMb = categories.reduce((acc, c) => acc + c.sizeMb, 0);

  const handleCategoryAction = async (cat: DiskCategory) => {
    if (tauriBridge.isTauri()) {
      if (cat.id === 'downloads') {
        onToast(await tauriBridge.revealDownloadsFolder());
        return;
      }
      try {
        const next = await parityBridge.cleanStorageCategory(cat.id);
        setCategories(
          next.map((it) => ({
            id: it.id,
            title: it.label,
            path: it.path,
            sizeMb: it.size_bytes / (1024 * 1024),
            actionLabel: it.cleanable ? 'Очистить' : 'Открыть папку',
            tone:
              it.id === 'downloads'
                ? 'accent'
                : it.id === 'music'
                  ? 'emerald'
                  : it.cleanable
                    ? 'amber'
                    : 'default',
          }))
        );
        onToast(`Очищено: ${cat.title}`);
      } catch (err) {
        onToast(`Ошибка очистки: ${err instanceof Error ? err.message : String(err)}`);
      }
      return;
    }
    if (cat.id === 'music') {
      const msg = await tauriBridge.revealUserDataFolder();
      onToast(msg);
      return;
    }
    if (cat.id === 'video') {
      setCategories((prev) => prev.map((c) => (c.id === 'video' ? { ...c, sizeMb: Math.max(0, Math.round(c.sizeMb * 0.65)) } : c)));
      onToast('Просмотренные офлайн-файлы удалены');
      return;
    }
    if (cat.id === 'cache') {
      setCategories((prev) => prev.map((c) => (c.id === 'cache' ? { ...c, sizeMb: 12 } : c)));
      onToast('Временный кэш очищен');
      return;
    }
    if (cat.id === 'p2p_blobs') {
      setCategories((prev) => prev.map((c) => (c.id === 'p2p_blobs' ? { ...c, sizeMb: 0.4 } : c)));
      onToast('Кэш вложений P2P очищен');
      return;
    }
    onToast('SQLite WAL чекпоинт (chat.db) выполнен');
  };

  const handleCreateSnapshot = async () => {
    if (tauriBridge.isTauri()) {
      try {
        const dbPath = await parityBridge.createDbBackup();
        onToast(`Снимок БД сохранён: ${dbPath}`);
        void refreshRealStorage(false);
        void refreshSnapshots();
      } catch (err) {
        onToast(`Ошибка бэкапа БД: ${err instanceof Error ? err.message : String(err)}`);
      }
      return;
    }
    const label = `Ручной снимок · ${new Date().toLocaleTimeString('ru-RU')}`;
    setSnapshots((prev) => [{ id: `s-${Date.now()}`, label, sizeKb: 151 }, ...prev].slice(0, 5));
    onToast('Снимок профиля сохранён (максимум 5)');
  };

  const handleExportZip = async () => {
    const res = await tauriBridge.exportProfileArchiveZip();
    onToast(`Архив сохранён: ${res.files_count} файл(ов), ${Math.round(res.size_bytes / 1024)} КБ`);
  };

  return (
    <>
      <section className="set-group">
        <div className="set-group-head">
          <span>Хранилище и очистка</span>
          <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
            <UiBadge tone="accent">Занято: {fmtSize(totalMb)}</UiBadge>
            <UiButton size="xs" onClick={() => void refreshRealStorage(true)}>
              Пересчитать
            </UiButton>
          </div>
        </div>
        <UiSettingsRow
          icon="folder"
          title="Портативная папка данных (UserData)"
          subtitle="Все базы SQLite WAL, конфиги и бэкапы рядом с AsrX.exe"
          statusNode={<UiBadge tone="emerald">Portable</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, width: '100%' }}>
              <input type="text" className="argus-inp mono" value={userdataPath} readOnly style={{ flex: 1, fontSize: 11 }} />
              <UiButton size="xs" onClick={async () => onToast(await tauriBridge.revealUserDataFolder())}>
                Открыть
              </UiButton>
            </div>
          }
        />
        {categories.map((cat) => (
          <UiSettingsRow
            key={cat.id}
            icon={cat.id === 'music' ? 'music' : cat.id === 'video' ? 'film' : 'hard-drive'}
            title={cat.title}
            subtitle={cat.path}
            statusNode={<UiBadge tone={cat.tone}>{fmtSize(cat.sizeMb)}</UiBadge>}
            controlNode={
              <UiButton size="xs" onClick={() => void handleCategoryAction(cat)}>
                {cat.actionLabel}
              </UiButton>
            }
          />
        ))}
        <UiSettingsRow
          icon="sparkles"
          title="Оптимизация кэша постеров и кадров"
          subtitle="Уменьшает объём UserData без удаления истории и раздач"
          statusNode={<UiBadge>Сжатие</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
              <UiButton
                size="xs"
                onClick={async () => {
                  try {
                    const st = await metadataBridge.pruneCacheFrames();
                    onToast(`Кэш сжат — актуально: ${st.size_text}`);
                    void refreshRealStorage(false);
                  } catch (err) {
                    onToast(`Ошибка сжатия: ${err instanceof Error ? err.message : String(err)}`);
                  }
                }}
              >
                Сжать кеш (убрать кадры)
              </UiButton>
              <UiButton
                size="xs"
                onClick={async () => {
                  try {
                    await metadataBridge.clearCache();
                    onToast('Кэш постеров очищен');
                    void refreshRealStorage(false);
                  } catch (err) {
                    onToast(`Ошибка очистки: ${err instanceof Error ? err.message : String(err)}`);
                  }
                }}
              >
                Очистить кеш постеров
              </UiButton>
              <UiButton
                size="xs"
                title="Удаляет временные папки WebView2Browser_* (куки UserData/cookies и пароли browser_vault.enc НЕ затрагиваются)"
                onClick={async () => {
                  try {
                    const { invokeTauri, isTauriRuntime } = await import('../../api/tauriBridge');
                    if (!isTauriRuntime()) {
                      onToast('Preview: кэш браузера очищен');
                      return;
                    }
                    const msg = await invokeTauri<string>('clear_browser_cache');
                    onToast(msg);
                    void refreshRealStorage(false);
                  } catch (err) {
                    onToast(`Ошибка очистки кэша браузера: ${err instanceof Error ? err.message : String(err)}`);
                  }
                }}
              >
                Очистить кэш браузера
              </UiButton>
            </div>
          }
        />
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span>Профиль AsrX и автобэкапы ({snapshots.length}/5)</span>
          <UiButton size="xs" variant="primary" onClick={handleCreateSnapshot}>
            Создать снимок
          </UiButton>
        </div>
        <UiSettingsRow
          icon="download"
          title="Экспорт и импорт профиля (.zip / JSON Bundle)"
          subtitle="design.json + layout.json + settings.json + table_v2_tabs.json + header_config.json"
          statusNode={<UiBadge tone="accent">ZIP / JSON</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', justifyContent: 'flex-end' }}>
              <input
                ref={importInputRef}
                type="file"
                accept=".json,application/json"
                style={{ display: 'none' }}
                onChange={(e) => void handleImportFile(e)}
              />
              <UiButton size="xs" variant="primary" onClick={() => void handleExportZip()}>
                Экспорт .zip
              </UiButton>
              <UiButton size="xs" onClick={() => void handleExportJson()}>
                Экспорт JSON
              </UiButton>
              <UiButton size="xs" onClick={() => importInputRef.current?.click()}>
                Импорт
              </UiButton>
            </div>
          }
        />
        {snapshots.map((snap) => (
          <UiSettingsRow
            key={snap.id}
            icon="clock"
            title={snap.label}
            subtitle="Автоснимок конфигурации (UserData/Backups/argus_snapshots)"
            statusNode={<UiBadge>{snap.sizeKb} КБ</UiBadge>}
            controlNode={
              <div style={{ display: 'flex', gap: 6 }}>
                <UiButton
                  size="xs"
                  onClick={async () => {
                    if (tauriBridge.isTauri()) {
                      try {
                        await invokeTauri('load_profile_snapshot', { id: snap.id });
                        onToast(`Снимок «${snap.label}» загружен (перезапустите для применения)`);
                      } catch (err) {
                        onToast(`Ошибка отката: ${err instanceof Error ? err.message : String(err)}`);
                      }
                      return;
                    }
                    onToast(`Откат к снимку «${snap.label}» выполнен`);
                  }}
                >
                  Откатить
                </UiButton>
                <UiButton size="xs" onClick={() => setSnapshots((prev) => prev.filter((s) => s.id !== snap.id))}>
                  Удалить
                </UiButton>
              </div>
            }
          />
        ))}
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span>Полный локальный бэкап</span>
          <UiBadge tone="emerald">SQLite WAL OK</UiBadge>
        </div>
        <UiSettingsRow
          icon="database"
          title="Расписание автобэкапа"
          subtitle="Включает app_data.db, историю, избранное и конфиги"
          statusNode={<UiBadge>{scheduleLabel}</UiBadge>}
          controlNode={
            <UiSelect
              value={backupSchedule}
              options={[
                { value: 'off', label: 'Выключено' },
                { value: 'daily', label: 'Ежедневно' },
                { value: 'weekly', label: 'Еженедельно' },
                { value: 'exit', label: 'При закрытии' },
              ]}
              onChange={setBackupSchedule}
            />
          }
        />
        <UiSettingsRow
          icon="lock"
          title="Включать зашифрованный secrets.enc"
          subtitle="Сохраняет токены и пароли WebDAV в зашифрованном виде"
          statusNode={<UiBadge tone={includeSecrets ? 'emerald' : 'default'}>{includeSecrets ? 'Да' : 'Нет'}</UiBadge>}
          controlNode={<UiSwitch checked={includeSecrets} onChange={setIncludeSecrets} label="secrets.enc" />}
        />
        <UiSettingsRow
          icon="shield"
          title="Операции резервного копирования"
          subtitle="Создание, восстановление и доступ к папке UserData/Backups"
          statusNode={<UiBadge tone="accent">v2</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
              <UiButton
                size="xs"
                variant="primary"
                onClick={async () => {
                  if (!tauriBridge.isTauri()) {
                    onToast('Полный бэкап доступен в Tauri v2');
                    return;
                  }
                  try {
                    const dbPath = await parityBridge.createDbBackup();
                    const zip = await tauriBridge.exportProfileArchiveZip();
                    onToast(`Бэкап создан: БД (${dbPath}) + ZIP (${zip.files_count} файл.)`);
                    void refreshRealStorage(false);
                  } catch (err) {
                    onToast(`Ошибка бэкапа: ${err instanceof Error ? err.message : String(err)}`);
                  }
                }}
              >
                Создать бэкап сейчас
              </UiButton>
              <UiButton
                size="xs"
                onClick={() => importInputRef.current?.click()}
              >
                Восстановить из JSON
              </UiButton>
              <UiButton
                size="xs"
                onClick={async () => {
                  const p = await tauriBridge.revealUserDataFolder();
                  onToast(`Бэкапы находятся в подпапке Backups: ${p}`);
                }}
              >
                Открыть папку
              </UiButton>
            </div>
          }
        />
      </section>
    </>
  );
};
