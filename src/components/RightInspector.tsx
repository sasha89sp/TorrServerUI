import React, { useEffect, useState } from 'react';
import type { DesignConfig, LayoutConfig, MediaRow, ZoneId } from '../types/argus';
import { ArgusIcon } from './ArgusIcon';
import { UiBadge } from './primitives/UiBadge';
import { UiButton } from './primitives/UiControl';
import { UiSurface } from './primitives/UiSurface';

interface RightInspectorProps {
  row: MediaRow | null;
  design: DesignConfig;
  layout: LayoutConfig;
  overlayMode: boolean;
  overlayOpen: boolean;
  onCloseOverlay: () => void;
  onOpenZoneModal: (zone: ZoneId) => void;
  onPlayRow: (row: MediaRow) => void;
  onRowAction: (actionId: string, row: MediaRow) => void;
  onUpdateNote: (id: string, note: string) => void;
  onToast: (msg: string) => void;
  editMode: boolean;
}

type InspectorTab = 'overview' | 'files' | 'peers' | 'frames';

export const RightInspector: React.FC<RightInspectorProps> = ({
  row,
  design,
  layout,
  overlayMode,
  overlayOpen,
  onCloseOverlay,
  onOpenZoneModal,
  onPlayRow,
  onRowAction,
  onUpdateNote,
  onToast,
  editMode,
}) => {
  const [tab, setTab] = useState<InspectorTab>('overview');
  const [selectedFiles, setSelectedFiles] = useState<Set<string>>(() => new Set());

  useEffect(() => {
    if (!row) {
      setSelectedFiles(new Set());
      return;
    }
    setSelectedFiles(new Set(row.files.slice(0, 1)));
  }, [row?.id]);

  if (!layout.zones.inspector.visible) return null;
  if (overlayMode && !overlayOpen) return null;

  const gridMode =
    layout.zones.inspector.grid === 'inherit' ? design.grid.mode : layout.zones.inspector.grid;

  const isMusicRow = row?.type === 'Трек' || row?.type === 'Альбом' || row?.type === 'Плейлист';
  const healthPct = row
    ? Math.max(5, Math.min(100, Math.round((row.seeds / Math.max(1, row.seeds + row.leechers)) * 100)))
    : 0;
  const progressPct = row ? Math.max(0, Math.min(100, Math.round(row.progress * 100))) : 0;

  const toggleFile = (file: string) => {
    setSelectedFiles((prev) => {
      const next = new Set(prev);
      if (next.has(file)) next.delete(file);
      else next.add(file);
      return next;
    });
  };

  return (
    <>
      {overlayMode && overlayOpen && <div className="insp-backdrop" onClick={onCloseOverlay} />}
      <UiSurface
        as="aside"
        className={`right-panel${overlayMode ? ' overlay' : ''}`}
        gridMode={gridMode}
        editable={editMode}
      >
        <div className="z6-tabs">
          <div style={{ display: 'flex', height: '100%' }}>
            {(
              [
                ['overview', 'Обзор'],
                ['files', `Файлы${row ? ` (${row.files.length})` : ''}`],
                ['peers', 'Пиры'],
                ['frames', 'Кадры'],
              ] as [InspectorTab, string][]
            ).map(([id, label]) => (
              <button
                key={id}
                type="button"
                className={`z6-tab${tab === id ? ' active' : ''}`}
                onClick={() => setTab(id)}
              >
                {label}
              </button>
            ))}
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 2 }}>
            <button
              type="button"
              className="btn-icon gear-btn"
              onClick={() => onOpenZoneModal('inspector')}
              title="Настройки Зоны 6 (Инспектор)"
            >
              <ArgusIcon name="gear" size={13} />
            </button>
            {overlayMode && (
              <button type="button" className="btn-icon" onClick={onCloseOverlay}>
                <ArgusIcon name="x" size={13} />
              </button>
            )}
          </div>
        </div>

        {!row ? (
          <div style={{ padding: 20, color: 'var(--text-muted)', fontSize: 12 }}>
            Выберите строку в таблице для просмотра деталей, файлов и пиров.
          </div>
        ) : (
          <>
            <div className="z6-body">
              <div className="z6-block">
                <div style={{ display: 'flex', gap: 10 }}>
                  <div
                    style={{
                      width: 62,
                      height: 86,
                      borderRadius: 5,
                      flexShrink: 0,
                      background: `linear-gradient(155deg, rgba(${row.poster_tint}, 0.92), rgba(${row.poster_tint}, 0.3))`,
                      border: '1px solid rgba(255,255,255,0.14)',
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'center',
                      fontWeight: 700,
                      fontSize: 16,
                      color: '#f8fafc',
                    }}
                  >
                    {row.poster_code}
                  </div>
                  <div style={{ minWidth: 0, flex: 1 }}>
                    <div style={{ fontWeight: 600, fontSize: 13.5, lineHeight: 1.25 }}>
                      {row.title}
                    </div>
                    <div style={{ fontSize: 11.2, color: 'var(--text-muted)', marginTop: 3 }}>
                      {isMusicRow
                        ? `${row.artist || 'Неизвестный'} · ${row.album || row.source || row.tracker}`
                        : `${row.year} · ${row.type} · ${row.tracker}`}
                    </div>
                    <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4, marginTop: 7 }}>
                      {row.kp && <UiBadge tone="amber">КП {row.kp.toFixed(1)}</UiBadge>}
                      {row.imdb && <UiBadge tone="accent">IMDb {row.imdb.toFixed(1)}</UiBadge>}
                      {row.format && <UiBadge tone="accent">{row.format}</UiBadge>}
                      {row.rgain && <UiBadge tone="emerald">RG {row.rgain}</UiBadge>}
                    </div>
                  </div>
                </div>
                {progressPct > 0 && progressPct < 100 && (
                  <div style={{ marginTop: 10 }}>
                    <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 10.5, color: 'var(--text-muted)', marginBottom: 4 }}>
                      <span>Загружено: {row.downloaded_gb.toFixed(1)} / {row.size_gb.toFixed(1)} ГБ</span>
                      <span className="mono tnum">{progressPct}%</span>
                    </div>
                    <div style={{ height: 4, borderRadius: 2, background: 'var(--bg-elevated)', overflow: 'hidden' }}>
                      <div style={{ width: `${progressPct}%`, height: '100%', background: 'var(--accent)' }} />
                    </div>
                  </div>
                )}
              </div>

              {tab === 'overview' && (
                <>
                  <div className="z6-block">
                    <table className="z6-kv tnum">
                      <tbody>
                        {isMusicRow ? (
                          <>
                            <tr><td>Формат</td><td>{row.format || '—'} {row.bitrate ? `${row.bitrate} kbps` : ''}</td></tr>
                            <tr><td>Длительность</td><td className="mono">{row.duration || '—'}</td></tr>
                            <tr><td>Источник</td><td>{row.source || row.tracker}</td></tr>
                            <tr><td>Статус</td><td>{row.offline_state === 'offline' ? 'Офлайн' : row.offline_state === 'cached' ? 'В кэше' : 'Онлайн'}</td></tr>
                          </>
                        ) : (
                          <>
                            <tr><td>Качество</td><td>{row.quality} {row.hdr !== '—' ? row.hdr : ''}</td></tr>
                            <tr><td>Размер</td><td className="mono">{row.size_gb >= 1 ? `${row.size_gb.toFixed(1)} GB` : `${Math.round(row.size_gb * 1024)} MB`}</td></tr>
                            <tr><td>Сиды / Личи</td><td className="mono">{row.seeds} / {row.leechers}</td></tr>
                            <tr><td>Статус</td><td>{row.status}</td></tr>
                            <tr><td>Infohash</td><td className="mono">{row.infohash.slice(0, 16)}…</td></tr>
                          </>
                        )}
                      </tbody>
                    </table>
                  </div>

                  <div className="z6-block">
                    <div style={{ fontSize: 11, color: 'var(--text-dim)', marginBottom: 5 }}>Описание</div>
                    <div style={{ fontSize: 11.6, color: 'var(--text-muted)', lineHeight: 1.45 }}>
                      {row.description}
                    </div>
                    <div style={{ fontSize: 11, color: 'var(--text-dim)', marginTop: 10, marginBottom: 4 }}>
                      Личная заметка (SQLite)
                    </div>
                    <textarea
                      className="argus-inp"
                      rows={2}
                      value={row.note}
                      onChange={(e) => onUpdateNote(row.id, e.target.value)}
                      placeholder="Добавить заметку…"
                      style={{ width: '100%', height: 'auto', padding: '6px 8px', resize: 'vertical' }}
                    />
                  </div>
                </>
              )}

              {tab === 'files' && (
                <div className="z6-block">
                  <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 8 }}>
                    <span style={{ fontSize: 11, color: 'var(--text-dim)' }}>
                      Выбрано: {selectedFiles.size} / {row.files.length}
                    </span>
                    <UiButton
                      size="xs"
                      onClick={() => {
                        if (selectedFiles.size === row.files.length) setSelectedFiles(new Set());
                        else setSelectedFiles(new Set(row.files));
                      }}
                    >
                      {selectedFiles.size === row.files.length ? 'Снять всё' : 'Выбрать все'}
                    </UiButton>
                  </div>
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                    {row.files.map((f) => {
                      const checked = selectedFiles.has(f);
                      return (
                        <button
                          key={f}
                          type="button"
                          onClick={() => toggleFile(f)}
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
                  <div style={{ display: 'flex', gap: 6, marginTop: 10 }}>
                    <UiButton
                      size="xs"
                      variant="primary"
                      style={{ flex: 1 }}
                      disabled={selectedFiles.size === 0}
                      onClick={() => onToast(`Запуск выбранных файлов (${selectedFiles.size})`)}
                    >
                      <ArgusIcon name="play" size={11} /> Воспр.
                    </UiButton>
                    <UiButton
                      size="xs"
                      style={{ flex: 1 }}
                      disabled={selectedFiles.size === 0}
                      onClick={() => onToast(`В очередь загрузок добавлено файлов: ${selectedFiles.size}`)}
                    >
                      <ArgusIcon name="download" size={11} /> Скачать
                    </UiButton>
                  </div>
                </div>
              )}

              {tab === 'peers' && (
                <div className="z6-block">
                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 6 }}>
                    <span style={{ fontSize: 11, color: 'var(--text-dim)' }}>Здоровье раздачи</span>
                    <UiBadge tone={healthPct >= 60 ? 'emerald' : healthPct >= 30 ? 'amber' : 'rose'}>
                      {healthPct}%
                    </UiBadge>
                  </div>
                  <div style={{ height: 5, borderRadius: 3, background: 'var(--bg-elevated)', overflow: 'hidden', marginBottom: 12 }}>
                    <div
                      style={{
                        width: `${healthPct}%`,
                        height: '100%',
                        background: healthPct >= 60 ? 'var(--emerald)' : healthPct >= 30 ? 'var(--amber)' : 'var(--rose)',
                      }}
                    />
                  </div>
                  <table className="z6-kv tnum">
                    <tbody>
                      <tr><td>Трекер</td><td>{row.tracker}</td></tr>
                      <tr><td>Сиды</td><td className="mono" style={{ color: 'var(--emerald)' }}>{row.seeds}</td></tr>
                      <tr><td>Личи</td><td className="mono" style={{ color: 'var(--amber)' }}>{row.leechers}</td></tr>
                      <tr><td>Пиры (всего)</td><td className="mono">{row.peers}</td></tr>
                      <tr><td>Скорость ↓ / ↑</td><td className="mono">{row.speed_dl_mb.toFixed(1)} / {row.speed_ul_mb.toFixed(1)} МБ/с</td></tr>
                      <tr><td>Рейтинг (Ratio)</td><td className="mono">{row.ratio.toFixed(2)}</td></tr>
                      <tr><td>ETA</td><td className="mono">{row.eta || '—'}</td></tr>
                    </tbody>
                  </table>
                  <div style={{ display: 'flex', gap: 6, marginTop: 12 }}>
                    <UiButton size="xs" style={{ flex: 1 }} onClick={() => onRowAction('act_copy_magnet', row)}>
                      <ArgusIcon name="copy" size={11} /> Magnet
                    </UiButton>
                    <UiButton size="xs" style={{ flex: 1 }} onClick={() => onToast(`Отправлено на Smart TV / LAN-мост: ${row.title}`)}>
                      <ArgusIcon name="tv" size={11} /> На ТВ
                    </UiButton>
                  </div>
                </div>
              )}

              {tab === 'frames' && (
                <div className="z6-block">
                  <div style={{ fontSize: 11, color: 'var(--text-dim)', marginBottom: 8 }}>
                    Превью-кадры и метаданные
                  </div>
                  <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 6 }}>
                    {[1, 2, 3, 4].map((idx) => (
                      <div
                        key={idx}
                        style={{
                          height: 62,
                          borderRadius: 5,
                          background: `linear-gradient(${120 + idx * 25}deg, rgba(${row.poster_tint}, 0.72), rgba(18, 22, 30, 0.92))`,
                          border: '1px solid var(--border-soft)',
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'center',
                          color: 'rgba(255,255,255,0.65)',
                          fontSize: 10.5,
                        }}
                      >
                        Кадр #{idx}
                      </div>
                    ))}
                  </div>
                  <div style={{ fontSize: 11, color: 'var(--text-muted)', marginTop: 10, lineHeight: 1.4 }}>
                    Источники кадров и постеров настраиваются в «Настройки → Метаданные» (каскад iTunes / TVMaze / TMDB / Кинопоиск).
                  </div>
                </div>
              )}
            </div>

            <div
              style={{
                padding: '9px 11px',
                borderTop: '1px solid var(--border)',
                background: 'var(--bg-surface)',
                display: 'flex',
                gap: 6,
              }}
            >
              <UiButton variant="primary" style={{ flex: 1 }} onClick={() => onPlayRow(row)}>
                <ArgusIcon name="play" size={13} />
                {isMusicRow
                  ? 'Слушать'
                  : row.status === 'Офлайн' || row.status === 'Офлайн автономно'
                    ? 'Открыть'
                    : 'Смотреть'}
              </UiButton>
              <UiButton
                title={isMusicRow ? 'Сохранить офлайн' : 'Скачать'}
                onClick={() => onRowAction(isMusicRow ? 'act_save_offline' : 'act_download', row)}
              >
                <ArgusIcon name="download" size={13} />
              </UiButton>
              <UiButton
                title={isMusicRow ? 'Нравится' : 'В избранное'}
                onClick={() => onRowAction(isMusicRow ? 'act_like' : 'act_favorite', row)}
              >
                <ArgusIcon name={isMusicRow ? 'heart' : 'star'} size={13} />
              </UiButton>
              <UiButton title="Отправить на Smart TV" onClick={() => onToast(`Отправка на Smart TV: ${row.title}`)}>
                <ArgusIcon name="tv" size={13} />
              </UiButton>
            </div>
          </>
        )}
      </UiSurface>
    </>
  );
};
