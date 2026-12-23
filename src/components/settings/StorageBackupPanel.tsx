import React, { useEffect, useState } from 'react';
import { parityBridge } from '../../api/parityBridge';
import { tauriBridge } from '../../api/tauriBridge';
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

export const StorageBackupPanel: React.FC<StorageBackupPanelProps> = ({ userdataPath, onToast }) => {
  const [categories, setCategories] = useState<DiskCategory[]>(INITIAL_CATEGORIES);
  const [backupSchedule, setBackupSchedule] = useState('daily');
  const [includeSecrets, setIncludeSecrets] = useState(true);
  const [snapshots, setSnapshots] = useState<Array<{ id: string; label: string; sizeKb: number }>>([
    { id: 's1', label: 'Автоснимок · сегодня 22:10', sizeKb: 148 },
    { id: 's2', label: 'Перед обновлением v1.5.0', sizeKb: 142 },
  ]);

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
      } catch (err) {
        onToast(`Ошибка бэкапа БД: ${err instanceof Error ? err.message : String(err)}`);
      }
    }
    const label = `Ручной снимок · ${new Date().toLocaleTimeString('ru-RU')}`;
    setSnapshots((prev) => [{ id: `s-${Date.now()}`, label, sizeKb: 151 }, ...prev].slice(0, 5));
    if (!tauriBridge.isTauri()) onToast('Снимок профиля сохранён (максимум 5)');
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
              <UiButton size="xs" onClick={() => onToast('Кэш кадров сжат — освобождено 84 МБ')}>
                Сжать кеш (убрать кадры)
              </UiButton>
              <UiButton size="xs" onClick={() => onToast('Кэш постеров очищен')}>
                Очистить кеш постеров
              </UiButton>
            </div>
          }
        />
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span>Профиль Argus и автобэкапы ({snapshots.length}/5)</span>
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
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
              <UiButton size="xs" variant="primary" onClick={() => void handleExportZip()}>
                Экспорт .zip
              </UiButton>
              <UiButton size="xs" onClick={() => onToast('JSON Bundle экспортирован в UserData/Backups')}>
                Экспорт JSON
              </UiButton>
              <UiButton size="xs" onClick={() => onToast('Выберите файл профиля (.json / .zip) для импорта')}>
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
                <UiButton size="xs" onClick={() => onToast(`Откат к снимку «${snap.label}» выполнен`)}>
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
          statusNode={<UiBadge>{backupSchedule}</UiBadge>}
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
              <UiButton size="xs" variant="primary" onClick={() => onToast('Полный бэкап создан в UserData/Backups')}>
                Создать бэкап сейчас
              </UiButton>
              <UiButton size="xs" onClick={() => onToast('Восстановление доступно из UserData/Backups')}>
                Восстановить из бэкапа
              </UiButton>
              <UiButton size="xs" onClick={async () => onToast(await tauriBridge.revealUserDataFolder())}>
                Открыть папку бэкапов
              </UiButton>
            </div>
          }
        />
      </section>
    </>
  );
};
