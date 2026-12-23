import React, { useState } from 'react';
import { ZONE_LABELS } from '../data/argusCatalog';
import type { DesignConfig, LayoutConfig, ProfileSnapshot, ZoneId } from '../types/argus';
import { ArgusIcon } from './ArgusIcon';
import { UiBadge } from './primitives/UiBadge';
import { UiButton } from './primitives/UiControl';

interface ConstructorViewProps {
  design: DesignConfig;
  layout: LayoutConfig;
  snapshots: ProfileSnapshot[];
  onOpenZoneModal: (zone: ZoneId) => void;
  onSaveSnapshot: () => void;
  onRestoreSnapshot: (snap: ProfileSnapshot) => void;
  onExportZip: () => void;
  onRevealUserData: () => void;
  onRescueReset: () => void;
}

const DEFAULT_MODULES = [
  'Поиск и Топ', 'Раздачи', 'Загрузки (Офлайн)', 'Моя волна (музыка)',
  'Сообщество', 'История и Избранное', 'Конструктор', 'Настройки',
  'Плеер MPV', 'Инспектор',
].map((name, i) => ({ id: `mod-${i}`, name, visible: true, pinned: i < 4 }));

export const ConstructorView: React.FC<ConstructorViewProps> = ({
  design,
  layout,
  snapshots,
  onOpenZoneModal,
  onSaveSnapshot,
  onRestoreSnapshot,
  onExportZip,
  onRevealUserData,
  onRescueReset,
}) => {
  const zoneKeys = Object.keys(ZONE_LABELS) as ZoneId[];
  const [presets, setPresets] = useState([
    { id: 'focus', label: '1/3 Focus', active: false },
    { id: 'split', label: '2/3 Split', active: true },
    { id: 'studio', label: '3/3 Full Studio', active: false },
  ]);
  const [newPresetName, setNewPresetName] = useState('');
  const [modules, setModules] = useState(DEFAULT_MODULES);
  const [extModules, setExtModules] = useState<string[]>([]);
  const [dragIdx, setDragIdx] = useState<number | null>(null);
  const [overIdx, setOverIdx] = useState<number | null>(null);

  const reorderMod = (from: number, to: number) => {
    if (from === to || from < 0 || to < 0 || from >= modules.length || to >= modules.length) return;
    setModules((prev) => {
      const next = [...prev];
      const [item] = next.splice(from, 1);
      next.splice(to, 0, item);
      return next;
    });
  };

  return (
    <div style={{ flex: 1, overflowY: 'auto', padding: 18, display: 'flex', flexDirection: 'column', gap: 16 }}>
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 10 }}>
        <div>
          <h2 style={{ margin: 0, fontSize: 16, fontWeight: 600 }}>Конструктор раскладки (7 зон Argus)</h2>
          <div style={{ fontSize: 11.8, color: 'var(--text-muted)', marginTop: 2 }}>
            Пресеты SQLite, порядок модулей, внешние плагины и спасение интерфейса (Ctrl+Shift+R).
          </div>
        </div>
        <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
          <UiButton variant="primary" onClick={onSaveSnapshot}>Сохранить снимок</UiButton>
          <UiButton onClick={onExportZip}>Архив .zip</UiButton>
          <UiButton onClick={onRevealUserData}>Папка UserData</UiButton>
          <UiButton variant="rose" onClick={onRescueReset}>Сброс (Ctrl+Shift+R)</UiButton>
        </div>
      </div>

      <div className="set-group">
        <div className="set-group-head">
          <span>Пресеты компоновки (SQLite workspace_presets)</span>
          <UiBadge tone="accent">{presets.length} пресетов</UiBadge>
        </div>
        <div style={{ padding: 12, display: 'flex', flexDirection: 'column', gap: 8 }}>
          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
            {presets.map((p) => (
              <div key={p.id} style={{ display: 'inline-flex', alignItems: 'center', gap: 4, padding: '4px 8px', border: '1px solid var(--border)', borderRadius: 5, background: 'var(--bg-input)' }}>
                <UiButton
                  size="xs"
                  variant={p.active ? 'primary' : 'default'}
                  onClick={() => setPresets((prev) => prev.map((x) => ({ ...x, active: x.id === p.id })))}
                >
                  {p.active ? `✓ ${p.label}` : p.label}
                </UiButton>
                {presets.length > 1 && (
                  <button
                    type="button"
                    style={{ background: 'none', border: 'none', color: 'var(--text-dim)', cursor: 'pointer', fontSize: 13 }}
                    onClick={() => setPresets((prev) => prev.filter((x) => x.id !== p.id))}
                    title="Удалить пресет"
                  >
                    ×
                  </button>
                )}
              </div>
            ))}
          </div>
          <div style={{ display: 'flex', gap: 6 }}>
            <input
              type="text"
              className="argus-inp"
              value={newPresetName}
              onChange={(e) => setNewPresetName(e.target.value)}
              placeholder="Название нового пресета…"
              style={{ flex: 1, maxWidth: 260, height: 26 }}
            />
            <UiButton
              size="xs"
              variant="accent"
              onClick={() => {
                const name = newPresetName.trim();
                if (!name) return;
                setPresets((prev) => [...prev.map((x) => ({ ...x, active: false })), { id: `p-${Date.now()}`, label: name, active: true }]);
                setNewPresetName('');
              }}
            >
              Сохранить пресет
            </UiButton>
          </div>
        </div>
      </div>

      <div className="set-group">
        <div className="set-group-head">
          <span>Порядок модулей и открепление окон ({modules.length})</span>
          <span style={{ fontSize: 10.8, fontWeight: 400, color: 'var(--text-dim)' }}>Перетаскивайте строки</span>
        </div>
        <div style={{ padding: 10, display: 'flex', flexDirection: 'column', gap: 4 }}>
          {modules.map((m, idx) => (
            <div
              key={m.id}
              draggable
              className={`dnd-row${dragIdx === idx ? ' dragging' : ''}${overIdx === idx && dragIdx !== idx ? ' drag-over' : ''}`}
              onDragStart={(e) => {
                setDragIdx(idx);
                e.dataTransfer.effectAllowed = 'move';
                e.dataTransfer.setData('text/plain', String(idx));
              }}
              onDragOver={(e) => {
                e.preventDefault();
                e.dataTransfer.dropEffect = 'move';
                if (overIdx !== idx) setOverIdx(idx);
              }}
              onDragLeave={() => {
                if (overIdx === idx) setOverIdx(null);
              }}
              onDrop={(e) => {
                e.preventDefault();
                const from = dragIdx ?? Number(e.dataTransfer.getData('text/plain'));
                if (!Number.isNaN(from)) reorderMod(from, idx);
                setDragIdx(null);
                setOverIdx(null);
              }}
              onDragEnd={() => {
                setDragIdx(null);
                setOverIdx(null);
              }}
              style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8, padding: '6px 10px', borderRadius: 4, background: 'var(--bg-input)', border: '1px solid var(--border-soft)', fontSize: 11.6 }}
            >
              <div style={{ display: 'flex', alignItems: 'center', gap: 8, minWidth: 0 }}>
                <span className="dnd-grip" title="Перетащить для изменения порядка">
                  <ArgusIcon name="grip" size={14} />
                </span>
                <span className="mono tnum" style={{ color: 'var(--text-dim)', width: 18 }}>{idx + 1}.</span>
                <strong style={{ opacity: m.visible ? 1 : 0.45 }}>{m.name}</strong>
                {m.pinned && <UiBadge tone="accent">Закреплён</UiBadge>}
              </div>
              <div style={{ display: 'flex', gap: 4, flexWrap: 'wrap' }}>
                <UiButton size="xs" onClick={() => setModules((prev) => prev.map((x) => (x.id === m.id ? { ...x, visible: !x.visible } : x)))}>
                  {m.visible ? 'Видим' : 'Скрыт'}
                </UiButton>
                <UiButton size="xs" onClick={() => setModules((prev) => prev.map((x) => (x.id === m.id ? { ...x, pinned: !x.pinned } : x)))}>
                  {m.pinned ? 'Открепить окно' : 'Закрепить'}
                </UiButton>
              </div>
            </div>
          ))}
        </div>
      </div>

      <div className="set-group">
        <div className="set-group-head">
          <span>Внешние модули (UserData/modules/*.exe)</span>
          <UiButton size="xs" onClick={() => setExtModules(['asrx-sample-plugin.exe (готов)'])}>
            Сканировать
          </UiButton>
        </div>
        <div style={{ padding: 12, fontSize: 11.4, color: 'var(--text-muted)' }}>
          {extModules.length === 0 ? 'Внешние плагины не обнаружены. Поместите .exe в UserData/modules/ и нажмите «Сканировать».' : extModules.join(', ')}
        </div>
      </div>

      <div style={{ flexShrink: 0, display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(260px, 1fr))', gap: 10 }}>
        {zoneKeys.map((id) => {
          const z = layout.zones[id];
          return (
            <div key={id} style={{ background: 'var(--bg-surface)', border: '1px solid var(--border)', borderRadius: 'var(--radius)', padding: 12, display: 'flex', flexDirection: 'column', gap: 8 }}>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                <strong style={{ fontSize: 12.2 }}>{ZONE_LABELS[id]}</strong>
                <UiBadge tone={z.visible ? 'emerald' : 'default'}>{z.visible ? 'Вкл' : 'Скрыта'}</UiBadge>
              </div>
              <div style={{ fontSize: 11, color: 'var(--text-muted)' }}>
                Сетка: {z.grid} · Капсулы: {z.capsules} · Область: {z.scope === 'tab' ? 'Своя' : 'Общая'}
              </div>
              <UiButton size="xs" onClick={() => onOpenZoneModal(id)}>Настроить зону</UiButton>
            </div>
          );
        })}
      </div>

      <div className="set-group">
        <div className="set-group-head"><span>Автоснимки профиля ({snapshots.length}/5)</span></div>
        <div style={{ padding: 12, display: 'flex', flexDirection: 'column', gap: 6 }}>
          {snapshots.length === 0 ? (
            <div style={{ fontSize: 11.5, color: 'var(--text-muted)' }}>Снимков пока нет. Нажмите «Сохранить снимок» для точки отката.</div>
          ) : (
            snapshots.map((snap) => (
              <div key={snap.id} style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', padding: '6px 10px', borderRadius: 4, background: 'var(--bg-input)', border: '1px solid var(--border-soft)' }}>
                <span style={{ fontSize: 11.6 }}>{snap.label} · {new Date(snap.created_at).toLocaleTimeString('ru-RU')}</span>
                <UiButton size="xs" onClick={() => onRestoreSnapshot(snap)}>Откатить</UiButton>
              </div>
            ))
          )}
        </div>
      </div>

      <div className="set-group">
        <div className="set-group-head"><span>Активный профиль (design.json v2)</span></div>
        <div style={{ padding: 12 }}><pre className="json-box">{JSON.stringify(design, null, 2)}</pre></div>
      </div>
    </div>
  );
};
