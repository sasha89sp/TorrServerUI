import React, { useEffect, useRef } from 'react';
import type { MediaRow } from '../../types/argus';
import type { ColumnPin, ColumnSpec } from '../../types/tableV2';
import { ArgusIcon } from '../ArgusIcon';

export type ContextMenuState =
  | { kind: 'row'; x: number; y: number; row: MediaRow }
  | { kind: 'header'; x: number; y: number; spec: ColumnSpec; currentPin: ColumnPin }
  | null;

interface TableContextMenuProps {
  menu: ContextMenuState;
  onClose: () => void;
  onRowAction: (actionId: string, row: MediaRow) => void;
  onOpenPlaylistPicker?: (row: MediaRow, anchor: { x: number; y: number }) => void;
  onOpenTvPicker?: (row: MediaRow, anchor: { x: number; y: number }) => void;
  onSortCol: (colId: string, desc: boolean) => void;
  onPinCol: (colId: string, pin: ColumnPin) => void;
  onHideCol: (colId: string) => void;
  onResetColWidth: (colId: string) => void;
  onOpenTableConfig: () => void;
  onOpenRowSizing?: () => void;
  isTrashTab?: boolean;
}

export const TableContextMenu: React.FC<TableContextMenuProps> = ({
  menu,
  onClose,
  onRowAction,
  onOpenPlaylistPicker,
  onOpenTvPicker,
  onSortCol,
  onPinCol,
  onHideCol,
  onResetColWidth,
  onOpenTableConfig,
  onOpenRowSizing,
  isTrashTab = false,
}) => {
  const ref = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!menu) return;
    const onDown = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) onClose();
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('mousedown', onDown);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('mousedown', onDown);
      window.removeEventListener('keydown', onKey);
    };
  }, [menu, onClose]);

  if (!menu) return null;

  const left = Math.max(8, Math.min(menu.x, window.innerWidth - 220));
  const top = Math.max(8, Math.min(menu.y, window.innerHeight - 320));

  return (
    <div ref={ref} className="vt-ctx-menu" style={{ left, top }}>
      {menu.kind === 'header' ? (
        <>
          <div style={{ padding: '4px 9px', fontSize: 10.5, color: 'var(--text-dim)', fontWeight: 600 }}>
            {menu.spec.label || 'Столбец'}
          </div>
          {menu.spec.sortable && (
            <>
              <button type="button" className="vt-ctx-item" onClick={() => { onSortCol(menu.spec.id, false); onClose(); }}>
                <ArgusIcon name="arrow-up" size={13} /> Сортировать по возрастанию
              </button>
              <button type="button" className="vt-ctx-item" onClick={() => { onSortCol(menu.spec.id, true); onClose(); }}>
                <ArgusIcon name="arrow-down" size={13} /> Сортировать по убыванию
              </button>
              <div className="vt-ctx-sep" />
            </>
          )}
          {menu.spec.id !== 'title' && (
            <>
              <button type="button" className="vt-ctx-item" onClick={() => { onPinCol(menu.spec.id, menu.currentPin === 'left' ? 'none' : 'left'); onClose(); }}>
                <ArgusIcon name="pin" size={13} /> {menu.currentPin === 'left' ? 'Открепить слева' : 'Закрепить слева'}
              </button>
              <button type="button" className="vt-ctx-item" onClick={() => { onResetColWidth(menu.spec.id); onClose(); }}>
                <ArgusIcon name="refresh" size={13} /> Сбросить ширину ({menu.spec.defaultWidth} px)
              </button>
              <button type="button" className="vt-ctx-item danger" onClick={() => { onHideCol(menu.spec.id); onClose(); }}>
                <ArgusIcon name="eye" size={13} /> Скрыть столбец
              </button>
              <div className="vt-ctx-sep" />
            </>
          )}
          {onOpenRowSizing && (
            <button type="button" className="vt-ctx-item" onClick={() => { onOpenRowSizing(); onClose(); }}>
              <ArgusIcon name="sliders" size={13} /> Высота и масштаб строк…
            </button>
          )}
          <button type="button" className="vt-ctx-item" onClick={() => { onOpenTableConfig(); onClose(); }}>
            <ArgusIcon name="settings" size={13} /> Настроить таблицу…
          </button>
        </>
      ) : isTrashTab ? (
        <>
          <div style={{ padding: '4px 9px', fontSize: 10.5, color: 'var(--text-dim)', fontWeight: 600, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
            {menu.row.title}
          </div>
          <button type="button" className="vt-ctx-item" onClick={() => { onRowAction('act_readd', menu.row); onClose(); }}>
            <ArgusIcon name="refresh" size={13} /> Восстановить из корзины
          </button>
          <button type="button" className="vt-ctx-item" onClick={() => { onRowAction('act_copy_hash', menu.row); onClose(); }}>
            <ArgusIcon name="copy" size={13} /> Копировать Infohash
          </button>
          <div className="vt-ctx-sep" />
          <button type="button" className="vt-ctx-item danger" onClick={() => { onRowAction('act_delete_disk', menu.row); onClose(); }}>
            <ArgusIcon name="trash" size={13} /> Удалить навсегда
          </button>
        </>
      ) : (
        <>
          <div style={{ padding: '4px 9px', fontSize: 10.5, color: 'var(--text-dim)', fontWeight: 600, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
            {menu.row.title}
          </div>
          <button type="button" className="vt-ctx-item" onClick={() => { onRowAction('act_play', menu.row); onClose(); }}>
            <ArgusIcon name="play" size={13} /> Воспроизвести / Открыть
          </button>
          <button
            type="button"
            className="vt-ctx-item"
            onClick={() => {
              if (onOpenTvPicker) onOpenTvPicker(menu.row, { x: menu.x, y: menu.y });
              else onRowAction('act_tv', menu.row);
              onClose();
            }}
          >
            <ArgusIcon name="tv" size={13} /> На ТВ (выбор / тест)…
          </button>
          <button type="button" className="vt-ctx-item" onClick={() => { onRowAction('act_download', menu.row); onClose(); }}>
            <ArgusIcon name="download" size={13} /> Скачать / Кэшировать
          </button>
          <button
            type="button"
            className="vt-ctx-item"
            onClick={() => {
              if (onOpenPlaylistPicker) onOpenPlaylistPicker(menu.row, { x: menu.x, y: menu.y });
              else onRowAction('act_add_playlist', menu.row);
              onClose();
            }}
          >
            <ArgusIcon name="bookmark" size={13} /> В плейлист / Переместить…
          </button>
          <button type="button" className="vt-ctx-item" onClick={() => { onRowAction('act_favorite', menu.row); onClose(); }}>
            <ArgusIcon name="star" size={13} /> {menu.row.in_lib ? 'Убрать из избранного' : 'В избранное'}
          </button>
          <button type="button" className="vt-ctx-item" onClick={() => { onRowAction('act_watched', menu.row); onClose(); }}>
            <ArgusIcon name="check" size={13} /> {menu.row.watched ? 'Снять отметку просмотра' : 'Отметить просмотренным'}
          </button>
          <div className="vt-ctx-sep" />
          <button type="button" className="vt-ctx-item" onClick={() => { onRowAction('act_copy_magnet', menu.row); onClose(); }}>
            <ArgusIcon name="hash" size={13} /> Копировать Magnet / ссылку
          </button>
          <button type="button" className="vt-ctx-item" onClick={() => { onRowAction('act_copy_hash', menu.row); onClose(); }}>
            <ArgusIcon name="copy" size={13} /> Копировать Infohash
          </button>
          <button type="button" className="vt-ctx-item" onClick={() => { onRowAction('act_versions', menu.row); onClose(); }}>
            <ArgusIcon name="layers" size={13} /> Все версии раздачи
          </button>
          <div className="vt-ctx-sep" />
          <button type="button" className="vt-ctx-item" onClick={() => { onRowAction('act_remove_list', menu.row); onClose(); }}>
            <ArgusIcon name="minus" size={13} /> Убрать из списка / плейлиста
          </button>
          <button type="button" className="vt-ctx-item danger" onClick={() => { onRowAction('act_delete_disk', menu.row); onClose(); }}>
            <ArgusIcon name="trash" size={13} /> Удалить из MatriX / с диска
          </button>
        </>
      )}
    </div>
  );
};
