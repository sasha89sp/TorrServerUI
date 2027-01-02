import React from 'react';
import type { DlnaSelfCheckReport } from '../../api/parityBridge';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton } from '../primitives/UiControl';

interface DlnaSelfCheckCardProps {
  report: DlnaSelfCheckReport;
  tvName?: string;
  canApplyMode: boolean;
  onApplyMode: (mode: 'direct' | 'mpegts' | 'hls') => void;
  onRecheck: () => void;
  checking?: boolean;
  onClose: () => void;
}

const MODE_LABELS: Record<string, string> = {
  direct: 'Direct (прямой поток)',
  mpegts: 'Remux (MPEG-TS)',
  hls: 'HLS (.m3u8)',
};

export const DlnaSelfCheckCard: React.FC<DlnaSelfCheckCardProps> = ({
  report,
  tvName,
  canApplyMode,
  onApplyMode,
  onRecheck,
  checking = false,
  onClose,
}) => {
  const caps = report.protocol_caps ?? null;
  const recMode =
    report.recommended_mode === 'hls' || report.recommended_mode === 'mpegts'
      ? report.recommended_mode
      : 'direct';

  const capItems: Array<{ label: string; ok: boolean }> = caps?.fetched
    ? [
        { label: 'MKV', ok: caps.supports_mkv },
        { label: 'MP4', ok: caps.supports_mp4 },
        { label: 'TS', ok: caps.supports_mpegts },
        { label: 'HLS', ok: caps.supports_hls },
        { label: 'HEVC', ok: caps.supports_hevc },
        { label: 'AC3', ok: caps.supports_ac3 },
        { label: 'EAC3', ok: caps.supports_eac3 },
        { label: 'DTS', ok: caps.supports_dts },
        { label: 'AAC', ok: caps.supports_aac },
        { label: 'FLAC', ok: caps.supports_flac },
      ]
    : [];

  return (
    <div
      style={{
        margin: '8px 14px 12px',
        padding: '10px 12px',
        borderRadius: 8,
        border: '1px solid var(--border-subtle, rgba(255,255,255,0.1))',
        background: 'var(--bg-elevated, rgba(255,255,255,0.03))',
        display: 'flex',
        flexDirection: 'column',
        gap: 8,
      }}
    >
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 8,
          flexWrap: 'wrap',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
          <ArgusIcon name="tv" size={14} />
          <strong style={{ fontSize: 12 }}>
            Самопроверка DLNA{tvName ? ` · ${tvName}` : ''}
          </strong>
          <UiBadge tone={report.bridge_echo_ok && !report.lan_is_virtual ? 'emerald' : 'amber'}>
            {report.bridge_echo_ok && !report.lan_is_virtual ? 'Сеть OK' : 'Проверьте сеть'}
          </UiBadge>
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
          <UiButton size="xs" disabled={checking} onClick={onRecheck}>
            {checking ? 'Проверка…' : 'Повторить'}
          </UiButton>
          <UiButton size="xs" onClick={onClose}>
            Закрыть
          </UiButton>
        </div>
      </div>

      <div
        style={{
          display: 'grid',
          gridTemplateColumns: 'repeat(auto-fit, minmax(175px, 1fr))',
          gap: 6,
          fontSize: 11.2,
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
          <span style={{ opacity: 0.72 }}>LAN:</span>
          <span className="mono tnum">{report.lan_ip}</span>
          <UiBadge tone={report.lan_is_virtual ? 'amber' : 'emerald'}>
            {report.lan_is_virtual ? 'VPN/вирт' : report.lan_preferred ? 'Фикс' : 'Физ'}
          </UiBadge>
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
          <span style={{ opacity: 0.72 }}>Мост :8091:</span>
          <UiBadge tone={report.bridge_echo_ok ? 'emerald' : 'rose'}>
            {report.bridge_echo_ok ? `OK (${report.bridge_echo_ms} мс)` : 'Нет ответа'}
          </UiBadge>
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
          <span style={{ opacity: 0.72 }}>ffmpeg:</span>
          <UiBadge tone={report.ffmpeg_found ? 'emerald' : 'amber'}>
            {report.ffmpeg_found ? 'Найден' : 'Не найден'}
          </UiBadge>
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
          <span style={{ opacity: 0.72 }}>ТВ:</span>
          <UiBadge tone={report.tv_reachable ? 'emerald' : 'amber'}>
            {report.tv_reachable ? report.tv_transport_state || 'Доступен' : 'Не ответил'}
          </UiBadge>
        </div>
      </div>

      {capItems.length > 0 && (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
          <span style={{ fontSize: 10.8, opacity: 0.72 }}>
            Кодеки из GetProtocolInfo ({caps?.supported_count ?? 0} профилей):
          </span>
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4 }}>
            {capItems.map((item) => (
              <UiBadge key={item.label} tone={item.ok ? 'emerald' : 'default'}>
                {item.ok ? '✓' : '—'} {item.label}
              </UiBadge>
            ))}
          </div>
        </div>
      )}

      {caps && !caps.fetched && caps.error && (
        <div style={{ fontSize: 11, opacity: 0.78 }}>
          GetProtocolInfo: {caps.error}
        </div>
      )}

      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 8,
          flexWrap: 'wrap',
          paddingTop: 4,
          borderTop: '1px solid var(--border-subtle, rgba(255,255,255,0.07))',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap', fontSize: 11.4 }}>
          <span style={{ opacity: 0.78 }}>Рекомендованный режим:</span>
          <UiBadge tone="accent">{MODE_LABELS[recMode] || recMode}</UiBadge>
        </div>
        {canApplyMode && (
          <UiButton size="xs" variant="primary" onClick={() => onApplyMode(recMode)}>
            Применить режим
          </UiButton>
        )}
      </div>

      {report.recommendations.length > 0 && (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 3, fontSize: 11, opacity: 0.88 }}>
          {report.recommendations.map((hint, idx) => (
            <div key={idx} style={{ display: 'flex', alignItems: 'flex-start', gap: 6 }}>
              <ArgusIcon name="info" size={12} />
              <span>{hint}</span>
            </div>
          ))}
        </div>
      )}
    </div>
  );
};
