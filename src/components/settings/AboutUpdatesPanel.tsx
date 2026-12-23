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
  { id: 'updater', label: 'Проверка релизов GitHub и открытие страницы скачивания для вашей ОС', area: 'Обновление' },
  { id: 'backup', label: 'Экспорт профиля .zip и восстановление настроек из снимка', area: 'Бэкап' },
];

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
  const [aboutReplay, setAboutReplay] = useState(0);
  const [checking, setChecking] = useState(false);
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
        onToast(`Установлена актуальная версия ${res.current_version}`);
      }
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    } finally {
      setChecking(false);
    }
  };

  const handleOpenReleases = async () => {
    const url = updateInfo?.release_url || 'https://github.com/sasha89sp/TorrServerUI/releases';
    try {
      await tauriBridge.openExternalUrl(url);
      onToast('Страница релизов отправлена системному браузеру');
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    }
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
    <>
      <section className="set-group">
        <div className="set-group-head">
          <span>О программе AsrX</span>
          <span className="tnum mono">v1.5.0</span>
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 20, padding: 20, flexWrap: 'wrap' }}>
          <div onClick={() => setAboutReplay((n) => n + 1)} style={{ cursor: 'pointer' }} title="Кликните для сборки">
            <AsrxIconCanvas
              size={96}
              styleId={design.icon_system.header.style}
              mode="swarm"
              gridSize={design.icon_system.grid_size}
              seamOpacityPct={design.icon_system.seam_opacity_pct}
              enabled={design.icon_system.enabled}
              glow
              replayKey={aboutReplay}
            />
          </div>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 6, flex: 1, minWidth: 260 }}>
            <div style={{ fontSize: 20, fontWeight: 700 }}>AsrX (TorrServerUI)</div>
            <div style={{ fontSize: 12, color: 'var(--text-muted)' }}>
              Параллельная миграция Rust + Tauri v2 · Этап 4 (управление процессами сайдкаров, проверка обновлений GitHub и подготовка к переключению).
            </div>
            <div style={{ fontSize: 11.2, color: 'var(--text-dim)' }}>
              Ядро: TorrServer / MatriX · rqbit · aria2c · libmpv · AmneziaWG / Tor · WebDAV · SQLite WAL · ProcessManager.
            </div>
            <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginTop: 6, flexWrap: 'wrap' }}>
              <UiButton variant="primary" size="xs" disabled={checking} onClick={() => void handleCheckUpdate()}>
                {checking ? 'Проверка…' : 'Проверить обновления AsrX'}
              </UiButton>
              <UiButton size="xs" onClick={() => void handleOpenReleases()}>
                Открыть релизы
              </UiButton>
              {updateInfo && (
                <UiBadge tone={updateInfo.error ? 'amber' : updateInfo.has_update ? 'accent' : 'emerald'}>
                  {updateInfo.error
                    ? 'Ошибка сети'
                    : updateInfo.has_update
                      ? `Новое: ${updateInfo.latest_version}`
                      : `Актуально (${updateInfo.latest_version})`}
                </UiBadge>
              )}
            </div>
          </div>
        </div>

        {updateInfo && (updateInfo.asset_name || updateInfo.notes_preview || updateInfo.error) && (
          <div
            style={{
              borderTop: '1px solid var(--border)',
              padding: '12px 20px',
              display: 'flex',
              flexDirection: 'column',
              gap: 6,
              fontSize: 11.4,
            }}
          >
            {updateInfo.asset_name && (
              <div style={{ display: 'flex', alignItems: 'center', gap: 8, color: 'var(--text-muted)' }}>
                <span>Сборка для ОС:</span>
                <span className="mono" style={{ color: 'var(--text)' }}>{updateInfo.asset_name}</span>
              </div>
            )}
            {updateInfo.error && (
              <div style={{ color: 'var(--amber)' }}>{updateInfo.error}</div>
            )}
            {updateInfo.notes_preview && (
              <div style={{ color: 'var(--text-dim)', whiteSpace: 'pre-wrap', lineHeight: 1.45 }}>
                {updateInfo.notes_preview}
              </div>
            )}
          </div>
        )}
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span>Чек-лист проверки Tauri v2 (QA)</span>
          <UiBadge tone={doneCount === TAURI_QA_ITEMS.length ? 'emerald' : 'default'}>
            {doneCount}/{TAURI_QA_ITEMS.length}
          </UiBadge>
        </div>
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
      </section>
    </>
  );
};
