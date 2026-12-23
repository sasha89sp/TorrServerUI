import React, { useState } from 'react';
import { tauriBridge } from '../../api/tauriBridge';
import type { DesignConfig } from '../../types/argus';
import type { AppUpdateCheckResult } from '../../types/stage3';
import { AsrxIconCanvas } from '../AsrxIconCanvas';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton } from '../primitives/UiControl';

interface AboutUpdatesPanelProps {
  design: DesignConfig;
  onToast: (msg: string) => void;
}

type AboutSubTab = 'overview' | 'guide' | 'qa' | 'oss';

interface QaItem {
  id: string;
  label: string;
  area: string;
}

const TAURI_QA_ITEMS: QaItem[] = [
  { id: 'portable', label: 'Портативный запуск рядом с AsrX.exe создаёт UserData/ и app_data.db', area: 'Portable' },
  { id: 'table', label: 'UnifiedTableV2: 138 колонок, D&D, ресайз, мульти-сортировка и 1000 строк', area: 'UI' },
  { id: 'sidecars', label: 'Sidecar Hub: запуск/стоп процессов с PID и чистое завершение при выходе', area: 'Sidecars' },
  { id: 'matrix', label: 'MatriX: проверка /echo, добавление magnet/infohash и запуск потока в mpv', area: 'MatriX' },
  { id: 'downloads', label: 'Офлайн-загрузки: инспектор Файл/ТВ-LAN/Движок/Место и BLAKE3', area: 'Загрузки' },
  { id: 'webdav', label: 'WebDAV: PROPFIND, SecretStore (DPAPI / мастер-пароль) и синхронизация', area: 'WebDAV' },
  { id: 'p2p', label: 'Сообщество P2P: relay-only, BIP39 (24 слова) и бэкап ключей', area: 'P2P' },
  { id: 'updater', label: 'Проверка релизов GitHub (RC / Стабильные) и открытие страницы загрузки', area: 'Обновление' },
  { id: 'backup', label: 'Экспорт профиля .zip и восстановление настроек из снимка', area: 'Бэкап' },
];

const GUIDE_SECTIONS = [
  { title: 'Быстрый старт', body: 'Запустите AsrX в портативном режиме — папка UserData создаётся рядом с бинарником. Проверьте статус MatriX и Lampa в левой панели.' },
  { title: 'Поиск, Раздачи и Офлайн-загрузки', body: 'Используйте фильтры периода/трекера/качества в Поиске, умные плейлисты в Раздачах и выбор движка (librqbit / aria2c / Гибрид / MatriX) в Загрузках.' },
  { title: 'Моя волна и Музыка', body: 'Слушайте Чарт или трекеры, формируйте очередь, скачивайте и раздавайте FLAC/MP3 из локальной папки музыки.' },
  { title: 'Smart TV и Lampa (:8091)', body: 'Включите LAN-мост в инспекторе «ТВ/LAN» или Настройках → «Загрузки и Lampa», скопируйте URL плагина и вставьте в Lampa на ТВ.' },
  { title: 'Сообщество P2P и Безопасность', body: 'По умолчанию включён Еко-режим (0 сокетов). Режим relay-only скрывает ваш IP. Ключи и ЛС защищаются BIP39 + Argon2id.' },
];

const CHANGELOG_TEXT = `## [1.5.1] — 2026-12-23
- Исправлено вертикальное обрезание карточек в «Конструкторе» (flex-shrink: 0 на .set-group).
- Заменены все стрелки перестановки ↑/↓ на перетаскивание мышью (Drag-and-Drop) в Конструкторе, Настройках музыки, таблице V2 и шапке.
- Подключены фильтры/контролы в Поиске, Раздачах, Загрузках (Офлайн) и Моей волне (выбор движка загрузок, фильтр плейлиста/периода/жанра/«— Мой», папка музыки, раздача, очистка истории/очереди с Undo, вставка magnet из буфера).
- Обновлена версия Tauri-клиента до v1.5.1.

## [1.5.0-rc-156] — 2026-12-23
- Полный функциональный паритет Rust + Tauri v2 + React с AsrX v1.5.0-rc-156.
- Настройки (14/14 модулей): WebDAV + SecretStore, Хранилище + автобэкапы, Диагностика + Live-профайлер + crash.log, О программе (4 вкладки), VPN/Win-прокси, P2P + BIP39.
- Рабочие панели: Питание/ОЗУ в боковом меню, 4-вкладочный инспектор Загрузок (Файл/ТВ-LAN/Движок/Место), фильтры Поиска, Раздач, Моей волны, Сообщества и Конструктора.`;

const QA_STORAGE_KEY = 'asrx.tauri_qa_checks.v1';

function loadCheckedQa(): Record<string, boolean> {
  try {
    const raw = localStorage.getItem(QA_STORAGE_KEY);
    if (raw) return JSON.parse(raw) as Record<string, boolean>;
  } catch {
    // ignore corrupt preview storage
  }
  return {};
}

export const AboutUpdatesPanel: React.FC<AboutUpdatesPanelProps> = ({ design, onToast }) => {
  const [subTab, setSubTab] = useState<AboutSubTab>('overview');
  const [aboutReplay, setAboutReplay] = useState(0);
  const [checking, setChecking] = useState(false);
  const [repo, setRepo] = useState('sasha89sp/TorrServerUI');
  const [channel, setChannel] = useState<'rc' | 'stable'>('rc');
  const [updateInfo, setUpdateInfo] = useState<AppUpdateCheckResult | null>(null);
  const [qaChecked, setQaChecked] = useState<Record<string, boolean>>(loadCheckedQa);

  const handleCheckUpdate = async () => {
    setChecking(true);
    try {
      const res = await tauriBridge.checkAppUpdate();
      setUpdateInfo(res);
      if (res.error) {
        onToast(`Ошибка проверки обновлений: ${res.error}`);
      } else if (res.has_update) {
        onToast(`Доступна новая версия ${res.latest_version}`);
      } else {
        onToast(`Установлена актуальная версия ${res.current_version} (${channel === 'rc' ? 'RC' : 'Стабильные'})`);
      }
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    } finally {
      setChecking(false);
    }
  };

  const handleOpenReleases = async () => {
    const url = updateInfo?.release_url || `https://github.com/${repo}/releases`;
    await tauriBridge.openExternalUrl(url);
    onToast('Страница релизов отправлена системному браузеру');
  };

  const toggleQa = (id: string) => {
    const next = { ...qaChecked, [id]: !qaChecked[id] };
    setQaChecked(next);
    try {
      localStorage.setItem(QA_STORAGE_KEY, JSON.stringify(next));
    } catch {
      // ignore quota errors
    }
  };

  const doneCount = TAURI_QA_ITEMS.filter((i) => qaChecked[i.id]).length;

  return (
    <section className="set-group">
      <div className="set-group-head">
        <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
          <span>О программе AsrX</span>
          <UiBadge tone="accent">v1.5.1</UiBadge>
        </div>
        <div style={{ display: 'flex', gap: 5, flexWrap: 'wrap' }}>
          {([
            ['overview', 'Обзор и обновления'],
            ['guide', 'Инструкция'],
            ['qa', `Чек-лист (QA) ${doneCount}/${TAURI_QA_ITEMS.length}`],
            ['oss', 'Open Source и История'],
          ] as const).map(([id, label]) => (
            <UiButton key={id} size="xs" variant={subTab === id ? 'primary' : 'default'} onClick={() => setSubTab(id)}>
              {label}
            </UiButton>
          ))}
        </div>
      </div>

      {subTab === 'overview' && (
        <div style={{ padding: 16, display: 'flex', flexDirection: 'column', gap: 14 }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 18, flexWrap: 'wrap' }}>
            <div onClick={() => setAboutReplay((n) => n + 1)} style={{ cursor: 'pointer' }} title="Кликните для сборки">
              <AsrxIconCanvas
                size={84}
                styleId={design.icon_system.header.style}
                mode="swarm"
                gridSize={design.icon_system.grid_size}
                seamOpacityPct={design.icon_system.seam_opacity_pct}
                enabled={design.icon_system.enabled}
                glow
                replayKey={aboutReplay}
              />
            </div>
            <div style={{ flex: 1, minWidth: 260, display: 'flex', flexDirection: 'column', gap: 6 }}>
              <div style={{ fontSize: 18, fontWeight: 700 }}>AsrX (TorrServerUI)</div>
              <div style={{ fontSize: 11.8, color: 'var(--text-muted)' }}>
                Rust + Tauri v2 · MatriX · rqbit · aria2c · libmpv · AmneziaWG / Tor · WebDAV · SQLite WAL · asrx-p2p.
              </div>
              <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', marginTop: 4 }}>
                <UiButton size="xs" onClick={() => setSubTab('guide')}>Открыть инструкцию</UiButton>
                <UiButton size="xs" onClick={() => setSubTab('qa')}>Чек-лист проверки (QA)</UiButton>
              </div>
            </div>
          </div>

          <div style={{ border: '1px solid var(--border)', borderRadius: 'var(--radius)', padding: 12, display: 'flex', flexDirection: 'column', gap: 8 }}>
            <div style={{ fontSize: 12, fontWeight: 600 }}>Обновления AsrX (GitHub Releases)</div>
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
              <input
                type="text"
                className="argus-inp mono"
                style={{ flex: 1, minWidth: 220, fontSize: 11 }}
                value={repo}
                onChange={(e) => setRepo(e.target.value)}
              />
              <UiButton size="xs" onClick={() => setRepo('sasha89sp/TorrServerUI')}>Сбросить</UiButton>
              <UiButton size="xs" variant="primary" disabled={checking} onClick={() => void handleCheckUpdate()}>
                {checking ? 'Проверка…' : 'Проверить обновления'}
              </UiButton>
            </div>
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}>
              <UiButton size="xs" onClick={() => void handleOpenReleases()}>Открыть релиз</UiButton>
              <UiButton size="xs" variant={channel === 'rc' ? 'accent' : 'default'} onClick={() => setChannel(channel === 'rc' ? 'stable' : 'rc')}>
                {channel === 'rc' ? '✓ Тестовые (RC)' : 'Стабильные'}
              </UiButton>
              <UiButton
                size="xs"
                onClick={() => {
                  if (navigator.clipboard) void navigator.clipboard.writeText(`https://github.com/${repo}/releases`);
                  onToast('Ссылка на релизы скопирована');
                }}
              >
                Копировать
              </UiButton>
              {updateInfo && (
                <UiBadge tone={updateInfo.error ? 'amber' : updateInfo.has_update ? 'accent' : 'emerald'}>
                  {updateInfo.error ? 'Ошибка сети' : updateInfo.has_update ? `Новое: ${updateInfo.latest_version}` : `Актуально (${updateInfo.latest_version})`}
                </UiBadge>
              )}
            </div>
            <div style={{ fontSize: 11, color: 'var(--text-dim)' }}>
              Текущая сборка: <span className="mono">AsrX-windows-x64-portable.zip</span>
            </div>
          </div>

          <pre className="json-box mono" style={{ maxHeight: 160, fontSize: 10.8 }}>{CHANGELOG_TEXT}</pre>
        </div>
      )}

      {subTab === 'guide' && (
        <div style={{ padding: 14, display: 'flex', flexDirection: 'column', gap: 10 }}>
          {GUIDE_SECTIONS.map((g) => (
            <div key={g.title} style={{ padding: '10px 14px', border: '1px solid var(--border)', borderRadius: 'var(--radius)', background: 'var(--bg-input)' }}>
              <div style={{ fontSize: 12.2, fontWeight: 600, marginBottom: 4 }}>{g.title}</div>
              <div style={{ fontSize: 11.4, color: 'var(--text-muted)', lineHeight: 1.45 }}>{g.body}</div>
            </div>
          ))}
        </div>
      )}

      {subTab === 'qa' && (
        <div>
          {TAURI_QA_ITEMS.map((item) => {
            const checked = Boolean(qaChecked[item.id]);
            return (
              <label
                key={item.id}
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 10,
                  padding: '9px 16px',
                  borderBottom: '1px solid var(--border)',
                  cursor: 'pointer',
                  fontSize: 11.8,
                }}
              >
                <input
                  type="checkbox"
                  checked={checked}
                  onChange={() => toggleQa(item.id)}
                  style={{ accentColor: 'var(--accent)', cursor: 'pointer' }}
                />
                <span style={{ flex: 1, color: checked ? 'var(--text-dim)' : 'var(--text)', textDecoration: checked ? 'line-through' : 'none' }}>
                  {item.label}
                </span>
                <UiBadge tone={checked ? 'emerald' : 'default'}>{item.area}</UiBadge>
              </label>
            );
          })}
        </div>
      )}

      {subTab === 'oss' && (
        <div style={{ padding: 14, display: 'flex', flexDirection: 'column', gap: 10 }}>
          <div style={{ fontSize: 11.6, color: 'var(--text-muted)' }}>
            Используемые компоненты: Tauri v2, React, Lucide Icons, Tokio, Reqwest, Rusqlite (WAL), TorrServer / MatriX, librqbit, aria2c, libmpv, AmneziaWG, Tor / lyrebird, iroh.
          </div>
          <pre className="json-box mono" style={{ maxHeight: 220, fontSize: 10.8 }}>{CHANGELOG_TEXT}</pre>
        </div>
      )}
    </section>
  );
};
