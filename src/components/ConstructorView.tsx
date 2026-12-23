import React from 'react';
import { ZONE_LABELS } from '../data/argusCatalog';
import type { DesignConfig, LayoutConfig, ProfileSnapshot, ZoneId } from '../types/argus';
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
  return (
    <div style={{ flex: 1, overflowY: 'auto', padding: 18, display: 'flex', flexDirection: 'column', gap: 16 }}>
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 10 }}>
        <div>
          <h2 style={{ margin: 0, fontSize: 16, fontWeight: 600 }}>Конструктор раскладки (7 зон Argus)</h2>
          <div style={{ fontSize: 11.8, color: 'var(--text-muted)', marginTop: 2 }}>
            Настройка зон, области действия («Общая / Своя»), резервных копий и спасения интерфейса (Ctrl+Shift+R).
          </div>
        </div>
        <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
          <UiButton variant="primary" onClick={onSaveSnapshot}>Сохранить снимок</UiButton>
          <UiButton onClick={onExportZip}>Архив .zip</UiButton>
          <UiButton onClick={onRevealUserData}>Папка UserData</UiButton>
          <UiButton variant="rose" onClick={onRescueReset}>Сброс (Ctrl+Shift+R)</UiButton>
        </div>
      </div>

      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(260px, 1fr))', gap: 10 }}>
        {zoneKeys.map((id) => {
          const z = layout.zones[id];
          return (
            <div
              key={id}
              style={{
                background: 'var(--bg-surface)',
                border: '1px solid var(--border)',
                borderRadius: 'var(--radius)',
                padding: 12,
                display: 'flex',
                flexDirection: 'column',
                gap: 8,
              }}
            >
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                <strong style={{ fontSize: 12.2 }}>{ZONE_LABELS[id]}</strong>
                <UiBadge tone={z.visible ? 'emerald' : 'default'}>
                  {z.visible ? 'Вкл' : 'Скрыта'}
                </UiBadge>
              </div>
              <div style={{ fontSize: 11, color: 'var(--text-muted)' }}>
                Сетка: {z.grid} · Капсулы: {z.capsules} · Область: {z.scope === 'tab' ? 'Своя' : 'Общая'}
              </div>
              <UiButton size="xs" onClick={() => onOpenZoneModal(id)}>
                Настроить зону
              </UiButton>
            </div>
          );
        })}
      </div>

      <div className="set-group">
        <div className="set-group-head">
          <span>Автоснимки профиля ({snapshots.length}/5)</span>
        </div>
        <div style={{ padding: 12, display: 'flex', flexDirection: 'column', gap: 6 }}>
          {snapshots.length === 0 ? (
            <div style={{ fontSize: 11.5, color: 'var(--text-muted)' }}>
              Снимков пока нет. Нажмите «Сохранить снимок» для точки отката.
            </div>
          ) : (
            snapshots.map((snap) => (
              <div
                key={snap.id}
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  padding: '6px 10px',
                  borderRadius: 4,
                  background: 'var(--bg-input)',
                  border: '1px solid var(--border-soft)',
                }}
              >
                <span style={{ fontSize: 11.6 }}>
                  {snap.label} · {new Date(snap.created_at).toLocaleTimeString('ru-RU')}
                </span>
                <UiButton size="xs" onClick={() => onRestoreSnapshot(snap)}>
                  Откатить
                </UiButton>
              </div>
            ))
          )}
        </div>
      </div>

      <div className="set-group">
        <div className="set-group-head"><span>Активный профиль (design.json v2)</span></div>
        <div style={{ padding: 12 }}>
          <pre className="json-box">{JSON.stringify(design, null, 2)}</pre>
        </div>
      </div>
    </div>
  );
};
