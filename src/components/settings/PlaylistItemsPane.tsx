import React, { useEffect, useMemo, useRef, useState } from 'react';
import { ArgusIcon } from '../ArgusIcon';
import type { UnifiedPlaylistNode } from './PlaylistTreeSidebar';

export interface UnifiedPlaylistItem {
  id: string;
  key: string;
  title: string;
  subtitle?: string;
  year?: number;
  tracker?: string;
  quality?: string;
  sizeText?: string;
  memberPlaylistIds: string[];
  raw?: unknown;
}

interface PlaylistItemsPaneProps {
  heading: string;
  breadcrumb?: string;
  items: UnifiedPlaylistItem[];
  playlists: UnifiedPlaylistNode[];
  sourcePlaylistId: string | null;
  onMoveItems: (itemIds: string[], toPlaylistId: string, copyOnly: boolean) => Promise<void> | void;
  onCreateAndMoveItems: (itemIds: string[], name: string) => Promise<void> | void;
  onRemoveItemsFromSource: (itemIds: string[]) => Promise<void> | void;
}

export const PlaylistItemsPane: React.FC<PlaylistItemsPaneProps> = ({
  heading,
  breadcrumb,
  items,
  playlists,
  sourcePlaylistId,
  onMoveItems,
  onCreateAndMoveItems,
  onRemoveItemsFromSource,
}) => {
  const [filter, setFilter] = useState('');
  const [sortBy, setSortBy] = useState<'title' | 'year' | 'tracker'>('title');
  const [sortDesc, setSortDesc] = useState(false);
  const [checked, setChecked] = useState<Set<string>>(new Set());
  const [activeId, setActiveId] = useState<string | null>(null);
  const [targetPlId, setTargetPlId] = useState<string>('');
  const [newPlDraft, setNewPlDraft] = useState('');
  const [busy, setBusy] = useState(false);
  const lastClickedIdxRef = useRef<number | null>(null);

  useEffect(() => {
    setChecked(new Set());
    setActiveId(null);
    lastClickedIdxRef.current = null;
  }, [sourcePlaylistId, heading]);

  const visible = useMemo(() => {
    const q = filter.trim().toLowerCase();
    const list = q
      ? items.filter((it) =>
          `${it.title} ${it.subtitle || ''} ${it.year || ''} ${it.tracker || ''} ${it.quality || ''} ${it.key}`
            .toLowerCase()
            .includes(q)
        )
      : items;
    return [...list].sort((a, b) => {
      let cmp = 0;
      if (sortBy === 'year') cmp = (a.year || 0) - (b.year || 0);
      else if (sortBy === 'tracker') cmp = (a.tracker || '').localeCompare(b.tracker || '', 'ru');
      else cmp = a.title.localeCompare(b.title, 'ru');
      return sortDesc ? -cmp : cmp;
    });
  }, [items, filter, sortBy, sortDesc]);

  const effectiveCheckedIds = useMemo(() => {
    const validIds = new Set(items.map((it) => it.id));
    return [...checked].filter((id) => validIds.has(id));
  }, [checked, items]);

  const allChecked = visible.length > 0 && visible.every((it) => checked.has(it.id));
  const activeItem =
    items.find((it) => it.id === activeId) ||
    (effectiveCheckedIds.length > 0 ? items.find((it) => it.id === effectiveCheckedIds[0]) : null) ||
    null;

  const destinationChoices = playlists.filter((p) => p.id !== sourcePlaylistId);
  const resolvedTargetId =
    destinationChoices.some((p) => p.id === targetPlId)
      ? targetPlId
      : destinationChoices[0]?.id || '';

  const toggleRow = (idx: number, id: string, shiftKey: boolean) => {
    setActiveId(id);
    setChecked((prev) => {
      const next = new Set(prev);
      if (shiftKey && lastClickedIdxRef.current !== null) {
        const lo = Math.min(lastClickedIdxRef.current, idx);
        const hi = Math.max(lastClickedIdxRef.current, idx);
        for (let i = lo; i <= hi; i++) {
          if (visible[i]) next.add(visible[i].id);
        }
      } else {
        if (next.has(id)) next.delete(id);
        else next.add(id);
      }
      return next;
    });
    lastClickedIdxRef.current = idx;
  };

  const runMove = async (copyOnly: boolean) => {
    if (!resolvedTargetId || effectiveCheckedIds.length === 0 || busy) return;
    setBusy(true);
    try {
      await onMoveItems(effectiveCheckedIds, resolvedTargetId, copyOnly);
      setChecked(new Set());
    } finally {
      setBusy(false);
    }
  };

  const runCreateAndMove = async (e: React.FormEvent) => {
    e.preventDefault();
    const name = newPlDraft.trim();
    if (!name || effectiveCheckedIds.length === 0 || busy) return;
    setBusy(true);
    try {
      await onCreateAndMoveItems(effectiveCheckedIds, name);
      setNewPlDraft('');
      setChecked(new Set());
    } finally {
      setBusy(false);
    }
  };

  const runRemove = async () => {
    if (!sourcePlaylistId || effectiveCheckedIds.length === 0 || busy) return;
    setBusy(true);
    try {
      await onRemoveItemsFromSource(effectiveCheckedIds);
      setChecked(new Set());
    } finally {
      setBusy(false);
    }
  };

  const plNameById = useMemo(() => {
    const map = new Map<string, string>();
    for (const p of playlists) map.set(p.id, p.name);
    return map;
  }, [playlists]);

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 8, minWidth: 0, flex: '1 1 360px' }}>
      {/* Header + search + sort */}
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8, flexWrap: 'wrap' }}>
        <div style={{ minWidth: 0 }}>
          <div style={{ fontSize: 12.6, fontWeight: 600, color: 'var(--text)' }}>
            {heading} <span className="mono tnum" style={{ color: 'var(--text-dim)', fontWeight: 400 }}>({visible.length})</span>
          </div>
          {breadcrumb && (
            <div style={{ fontSize: 10.4, color: 'var(--text-dim)' }}>{breadcrumb}</div>
          )}
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
          <input
            type="text"
            className="argus-inp"
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
            placeholder="Поиск по записям…"
            style={{ width: 'min(220px, 55vw)', height: 26, fontSize: 11.4, padding: '0 8px' }}
          />
          <select
            className="argus-inp"
            value={`${sortBy}:${sortDesc ? 'd' : 'a'}`}
            onChange={(e) => {
              const [col, dir] = e.target.value.split(':');
              setSortBy((col === 'year' || col === 'tracker' ? col : 'title'));
              setSortDesc(dir === 'd');
            }}
            style={{ height: 26, fontSize: 11.2, padding: '0 6px' }}
          >
            <option value="title:a">Имя А→Я</option>
            <option value="title:d">Имя Я→А</option>
            <option value="year:d">Год ↓</option>
            <option value="tracker:a">Источник А→Я</option>
          </select>
        </div>
      </div>

      {/* Action toolbar when items checked */}
      {effectiveCheckedIds.length > 0 && (
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: 6,
            flexWrap: 'wrap',
            padding: '6px 8px',
            borderRadius: 6,
            background: 'rgba(var(--accent-rgb), 0.1)',
            border: '1px solid rgba(var(--accent-rgb), 0.3)',
          }}
        >
          <span className="argus-badge accent">Выбрано: {effectiveCheckedIds.length}</span>
          {destinationChoices.length > 0 && (
            <>
              <select
                className="argus-inp"
                value={resolvedTargetId}
                onChange={(e) => setTargetPlId(e.target.value)}
                style={{ height: 24, fontSize: 11.2, padding: '0 6px', maxWidth: 180 }}
              >
                {destinationChoices.map((p) => (
                  <option key={p.id} value={p.id}>{p.name}</option>
                ))}
              </select>
              <button
                type="button"
                className="argus-btn xs primary"
                disabled={busy}
                onClick={() => void runMove(false)}
              >
                {sourcePlaylistId ? 'Перенести' : 'Добавить'}
              </button>
              {sourcePlaylistId && (
                <button
                  type="button"
                  className="argus-btn xs"
                  disabled={busy}
                  onClick={() => void runMove(true)}
                  title="Скопировать в выбранный плейлист, оставив в текущем"
                >
                  + Копировать
                </button>
              )}
            </>
          )}
          <form onSubmit={(e) => void runCreateAndMove(e)} style={{ display: 'inline-flex', gap: 4 }}>
            <input
              type="text"
              className="argus-inp"
              value={newPlDraft}
              onChange={(e) => setNewPlDraft(e.target.value)}
              placeholder="Новый и перенести…"
              style={{ width: 136, height: 24, fontSize: 11, padding: '0 6px' }}
            />
            <button type="submit" className="argus-btn xs" disabled={busy || !newPlDraft.trim()}>ОК</button>
          </form>
          {sourcePlaylistId && (
            <button
              type="button"
              className="argus-btn xs rose"
              disabled={busy}
              onClick={() => void runRemove()}
              title="Убрать отмеченные только из этого плейлиста (файлы на диске и в MatriX сохраняются)"
            >
              <ArgusIcon name="x" size={11} /> Убрать
            </button>
          )}
          <button
            type="button"
            className="argus-btn xs"
            style={{ marginLeft: 'auto' }}
            onClick={() => setChecked(new Set())}
          >
            Снять
          </button>
        </div>
      )}

      {/* Items table (Firefox Library style) */}
      <div
        style={{
          border: '1px solid var(--border-soft)',
          borderRadius: 6,
          overflow: 'auto',
          maxHeight: 360,
          background: 'var(--bg-table)',
        }}
      >
        <table className="vt-table" style={{ width: '100%', minWidth: 460 }}>
          <thead>
            <tr>
              <th style={{ width: 34, textAlign: 'center', position: 'sticky', top: 0 }}>
                <input
                  type="checkbox"
                  checked={allChecked}
                  onChange={() => {
                    if (allChecked) setChecked(new Set());
                    else setChecked(new Set(visible.map((it) => it.id)));
                  }}
                  style={{ accentColor: 'var(--accent)', cursor: 'pointer' }}
                  aria-label="Выбрать все записи"
                />
              </th>
              <th style={{ textAlign: 'left', padding: '0 8px', position: 'sticky', top: 0 }}>Название</th>
              <th style={{ width: 58, textAlign: 'center', position: 'sticky', top: 0 }}>Год</th>
              <th style={{ width: 96, textAlign: 'left', padding: '0 6px', position: 'sticky', top: 0 }}>Источник</th>
              <th style={{ width: 130, textAlign: 'left', padding: '0 6px', position: 'sticky', top: 0 }}>Плейлисты</th>
            </tr>
          </thead>
          <tbody>
            {visible.length === 0 ? (
              <tr>
                <td colSpan={5} style={{ padding: 20, textAlign: 'center', color: 'var(--text-dim)', fontSize: 11.8 }}>
                  В этом разделе пока нет записей.
                </td>
              </tr>
            ) : (
              visible.map((it, idx) => {
                const isChk = checked.has(it.id);
                const isAct = activeId === it.id;
                const plLabels = it.memberPlaylistIds
                  .map((id) => plNameById.get(id))
                  .filter(Boolean) as string[];
                return (
                  <tr
                    key={it.id}
                    draggable
                    onDragStart={(e) => {
                      const ids = isChk && effectiveCheckedIds.length > 0 ? effectiveCheckedIds : [it.id];
                      e.dataTransfer.setData('application/x-asrx-kind', 'items');
                      e.dataTransfer.setData('text/plain', JSON.stringify(ids));
                      e.dataTransfer.effectAllowed = 'copyMove';
                    }}
                    onClick={(e) => toggleRow(idx, it.id, e.shiftKey)}
                    style={{
                      cursor: 'pointer',
                      height: 30,
                      background: isChk
                        ? 'rgba(var(--accent-rgb), 0.14)'
                        : isAct
                          ? 'var(--bg-row-hover)'
                          : undefined,
                    }}
                  >
                    <td style={{ textAlign: 'center', padding: 0 }}>
                      <input
                        type="checkbox"
                        checked={isChk}
                        onChange={() => undefined}
                        style={{ accentColor: 'var(--accent)', cursor: 'pointer', pointerEvents: 'none' }}
                        aria-label={`Выбрать ${it.title}`}
                      />
                    </td>
                    <td style={{ padding: '0 8px', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', fontSize: 11.8 }}>
                      {it.title}
                    </td>
                    <td className="mono tnum" style={{ textAlign: 'center', fontSize: 11, color: 'var(--text-muted)' }}>
                      {it.year && it.year > 0 ? it.year : '—'}
                    </td>
                    <td style={{ padding: '0 6px', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', fontSize: 11, color: 'var(--text-muted)' }}>
                      {it.tracker || it.quality || '—'}
                    </td>
                    <td style={{ padding: '0 6px', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', fontSize: 10.6, color: 'var(--accent)' }}>
                      {plLabels.length > 0 ? plLabels.join(', ') : '—'}
                    </td>
                  </tr>
                );
              })
            )}
          </tbody>
        </table>
      </div>

      {/* Bottom details pane (like Firefox Bookmarks Library) */}
      <div
        style={{
          padding: '8px 10px',
          borderRadius: 6,
          background: 'var(--card-subtle-bg)',
          border: '1px solid var(--border-soft)',
          fontSize: 11.2,
          display: 'flex',
          flexDirection: 'column',
          gap: 3,
          minHeight: 54,
        }}
      >
        {activeItem ? (
          <>
            <div style={{ fontWeight: 600, color: 'var(--text)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
              {activeItem.title}
            </div>
            <div style={{ color: 'var(--text-muted)', display: 'flex', gap: 10, flexWrap: 'wrap' }}>
              {activeItem.year ? <span>Год: {activeItem.year}</span> : null}
              {activeItem.quality ? <span>Качество: {activeItem.quality}</span> : null}
              {activeItem.sizeText ? <span>Размер: {activeItem.sizeText}</span> : null}
              <span className="mono" style={{ opacity: 0.78 }}>ID: {activeItem.key}</span>
            </div>
          </>
        ) : (
          <span style={{ color: 'var(--text-dim)' }}>
            Выберите запись (клик или Shift+клик для диапазона), чтобы перенести, скопировать или посмотреть детали.
          </span>
        )}
      </div>
    </div>
  );
};
