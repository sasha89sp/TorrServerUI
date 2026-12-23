import React, { useState } from 'react';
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
  onUpdateNote: (id: string, note: string) => void;
  editMode: boolean;
}

export const RightInspector: React.FC<RightInspectorProps> = ({
  row,
  design,
  layout,
  overlayMode,
  overlayOpen,
  onCloseOverlay,
  onOpenZoneModal,
  onPlayRow,
  onUpdateNote,
  editMode,
}) => {
  const [tab, setTab] = useState<'overview' | 'frames'>('overview');
  if (!layout.zones.inspector.visible) return null;
  if (overlayMode && !overlayOpen) return null;

  const gridMode =
    layout.zones.inspector.grid === 'inherit' ? design.grid.mode : layout.zones.inspector.grid;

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
            <button
              type="button"
              className={`z6-tab${tab === 'overview' ? ' active' : ''}`}
              onClick={() => setTab('overview')}
            >
              Обзор
            </button>
            <button
              type="button"
              className={`z6-tab${tab === 'frames' ? ' active' : ''}`}
              onClick={() => setTab('frames')}
            >
              Кадры
            </button>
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
            Выберите строку в таблице для просмотра деталей и файлов.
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
                  <div style={{ minWidth: 0 }}>
                    <div style={{ fontWeight: 600, fontSize: 13.5, lineHeight: 1.25 }}>
                      {row.title}
                    </div>
                    <div style={{ fontSize: 11.2, color: 'var(--text-muted)', marginTop: 3 }}>
                      {row.year} · {row.type} · {row.tracker}
                    </div>
                    <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4, marginTop: 7 }}>
                      {row.kp && <UiBadge tone="amber">КП {row.kp.toFixed(1)}</UiBadge>}
                      {row.imdb && <UiBadge tone="accent">IMDb {row.imdb.toFixed(1)}</UiBadge>}
                      {row.format && <UiBadge tone="accent">{row.format}</UiBadge>}
                    </div>
                  </div>
                </div>
              </div>

              {tab === 'overview' ? (
                <>
                  <div className="z6-block">
                    <table className="z6-kv tnum">
                      <tbody>
                        <tr><td>Качество</td><td>{row.quality} {row.hdr !== '—' ? row.hdr : ''}</td></tr>
                        <tr><td>Размер</td><td className="mono">{row.size_gb >= 1 ? `${row.size_gb.toFixed(1)} GB` : `${Math.round(row.size_gb * 1024)} MB`}</td></tr>
                        <tr><td>Сиды / Личи</td><td className="mono">{row.seeds} / {row.leechers}</td></tr>
                        <tr><td>Статус</td><td>{row.status}</td></tr>
                        <tr><td>Infohash</td><td className="mono">{row.infohash}</td></tr>
                      </tbody>
                    </table>
                  </div>

                  <div className="z6-block">
                    <div style={{ fontSize: 11, color: 'var(--text-dim)', marginBottom: 6 }}>
                      Файлы внутри ({row.files.length})
                    </div>
                    <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                      {row.files.map((f) => (
                        <div
                          key={f}
                          className="mono"
                          style={{
                            fontSize: 10.6,
                            padding: '4px 6px',
                            borderRadius: 4,
                            background: 'var(--bg-input)',
                            border: '1px solid var(--border-soft)',
                            overflow: 'hidden',
                            textOverflow: 'ellipsis',
                            whiteSpace: 'nowrap',
                          }}
                        >
                          {f}
                        </div>
                      ))}
                    </div>
                  </div>

                  <div className="z6-block">
                    <div style={{ fontSize: 11, color: 'var(--text-dim)', marginBottom: 5 }}>
                      Описание
                    </div>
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
              ) : (
                <div className="z6-block" style={{ color: 'var(--text-muted)', fontSize: 11.6 }}>
                  Превью кадров будет подгружаться через Rust-кэш метаданных на Этапе 3.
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
                {row.status === 'Офлайн' || row.status === 'Офлайн автономно' ? 'Открыть' : 'Смотреть'}
              </UiButton>
              <UiButton title="Скачать" onClick={() => onPlayRow(row)}>
                <ArgusIcon name="download" size={13} />
              </UiButton>
              <UiButton title="В избранное">
                <ArgusIcon name="star" size={13} />
              </UiButton>
            </div>
          </>
        )}
      </UiSurface>
    </>
  );
};
