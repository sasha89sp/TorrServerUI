import React from 'react';
import { formatLibreGetTime, type LibreGetAudioController } from '../../hooks/useLibreGetAudioPlayer';
import type {
  LibreGetBridgeStatus,
  LibreGetProbeResult,
  LibreGetQualityPreset,
} from '../../types/libreget';
import { ArgusIcon } from '../ArgusIcon';

export type LibreGetRightTab = 'probe' | 'queue' | 'bridge';

interface LibreGetRightPanelProps {
  activeTab: LibreGetRightTab;
  onSelectTab: (tab: LibreGetRightTab) => void;
  onClose: () => void;
  probe: LibreGetProbeResult | null;
  probing: boolean;
  quality: LibreGetQualityPreset;
  selectedFormatId: string;
  embedSubs: boolean;
  onChangeFormatId: (id: string) => void;
  onToggleEmbedSubs: (v: boolean) => void;
  onStartProbeDownload: () => void;
  onClearProbe: () => void;
  onProbeInputUrl: () => void;
  player: LibreGetAudioController;
  bridge: LibreGetBridgeStatus | null;
  browserUrl: string;
  cookieDomain: string;
  cookieText: string;
  onChangeBrowserUrl: (v: string) => void;
  onChangeCookieDomain: (v: string) => void;
  onChangeCookieText: (v: string) => void;
  onExportExtension: () => void;
  onOpenInAppBrowser: () => void;
  onImportCookies: () => void;
  embedded?: boolean;
}

export const LibreGetRightPanel: React.FC<LibreGetRightPanelProps> = ({
  activeTab,
  onSelectTab,
  onClose,
  probe,
  probing,
  quality,
  selectedFormatId,
  embedSubs,
  onChangeFormatId,
  onToggleEmbedSubs,
  onStartProbeDownload,
  onClearProbe,
  onProbeInputUrl,
  player,
  bridge,
  browserUrl,
  cookieDomain,
  cookieText,
  onChangeBrowserUrl,
  onChangeCookieDomain,
  onChangeCookieText,
  onExportExtension,
  onOpenInAppBrowser,
  onImportCookies,
  embedded = false,
}) => {
  return (
    <aside
      style={
        embedded
          ? {
              width: '100%',
              flex: 1,
              minWidth: 0,
              display: 'flex',
              flexDirection: 'column',
              background: 'var(--bg-chrome)',
              minHeight: 0,
              overflow: 'hidden',
            }
          : {
              width: 304,
              minWidth: 256,
              maxWidth: '100vw',
              flexShrink: 0,
              display: 'flex',
              flexDirection: 'column',
              borderLeft: '1px solid var(--border)',
              background: 'var(--bg-chrome)',
              minHeight: 0,
              overflow: 'hidden',
            }
      }
    >
      {/* Top tab strip (full height panel header) */}
      <div
        style={{
          height: 38,
          padding: '0 8px',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 4,
          borderBottom: '1px solid var(--border-soft)',
          flexShrink: 0,
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 3 }}>
          <button
            type="button"
            className={`argus-btn xs${activeTab === 'probe' ? ' accent' : ''}`}
            onClick={() => onSelectTab('probe')}
          >
            Форматы
          </button>
          <button
            type="button"
            className={`argus-btn xs${activeTab === 'queue' ? ' accent' : ''}`}
            onClick={() => onSelectTab('queue')}
          >
            Очередь ({player.queue.length})
          </button>
          <button
            type="button"
            className={`argus-btn xs${activeTab === 'bridge' ? ' accent' : ''}`}
            onClick={() => onSelectTab('bridge')}
          >
            Cookies
          </button>
        </div>
        <button type="button" className="btn-icon" title="Скрыть панель" onClick={onClose}>
          <ArgusIcon name="x" size={13} />
        </button>
      </div>

      {/* Scrollable Body */}
      <div style={{ flex: 1, minHeight: 0, overflowY: 'auto', padding: 10, display: 'flex', flexDirection: 'column', gap: 10 }}>
        {activeTab === 'probe' && (
          <>
            {probing ? (
              <div
                style={{
                  padding: 18,
                  borderRadius: 'var(--radius)',
                  border: '1px dashed rgba(var(--accent-rgb), 0.4)',
                  background: 'var(--bg-surface)',
                  textAlign: 'center',
                  fontSize: 12,
                  color: 'var(--accent)',
                }}
              >
                Анализ URL и доступных форматов…
              </div>
            ) : probe ? (
              <div
                style={{
                  padding: 10,
                  borderRadius: 'var(--radius)',
                  background: 'var(--bg-surface)',
                  border: '1px solid rgba(var(--accent-rgb), 0.42)',
                  display: 'flex',
                  flexDirection: 'column',
                  gap: 8,
                }}
              >
                {probe.thumbnail && (
                  <img
                    src={probe.thumbnail}
                    alt=""
                    referrerPolicy="no-referrer"
                    style={{
                      width: '100%',
                      height: 132,
                      objectFit: 'cover',
                      borderRadius: 5,
                      border: '1px solid var(--border)',
                    }}
                  />
                )}
                <div style={{ fontWeight: 600, fontSize: 12.8, lineHeight: 1.35 }}>{probe.title}</div>
                <div style={{ display: 'flex', flexWrap: 'wrap', gap: 5, fontSize: 11, color: 'var(--text-muted)' }}>
                  <span>{probe.extractor}</span>
                  {probe.uploader && <span>· {probe.uploader}</span>}
                  {probe.duration_str && <span>· {probe.duration_str}</span>}
                  {probe.is_playlist && <span style={{ color: 'var(--accent)' }}>· Плейлист ({probe.playlist_count})</span>}
                  {probe.proxy_used && <span style={{ color: 'var(--emerald)' }}>· Прокси: {probe.proxy_used}</span>}
                </div>
                {probe.already_downloaded_path && (
                  <div
                    style={{
                      fontSize: 11,
                      color: 'var(--amber)',
                      padding: '5px 7px',
                      borderRadius: 4,
                      background: 'rgba(245,158,11,0.1)',
                      border: '1px solid rgba(245,158,11,0.3)',
                      wordBreak: 'break-all',
                    }}
                  >
                    Уже скачано ранее: {probe.already_downloaded_path}
                  </div>
                )}
                {probe.formats.length > 0 && (
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                    <span style={{ fontSize: 10.5, color: 'var(--text-dim)', textTransform: 'uppercase' }}>
                      Выбор формата
                    </span>
                    <select
                      className="argus-select"
                      style={{ width: '100%' }}
                      value={selectedFormatId}
                      onChange={(e) => onChangeFormatId(e.target.value)}
                    >
                      <option value="">По пресету ({quality})</option>
                      {probe.formats.map((f) => (
                        <option key={f.format_id} value={f.format_id}>
                          {f.resolution} · {f.ext.toUpperCase()}
                          {f.fps ? ` ${Math.round(f.fps)}fps` : ''}
                          {f.filesize_mb ? ` (~${f.filesize_mb.toFixed(1)} МБ)` : ''}
                          {f.has_video && !f.has_audio ? ' [без звука -> склейка]' : ''}
                        </option>
                      ))}
                    </select>
                  </div>
                )}
                {probe.subtitles.length > 0 && (
                  <label style={{ display: 'inline-flex', alignItems: 'center', gap: 6, fontSize: 11.5, cursor: 'pointer' }}>
                    <input
                      type="checkbox"
                      checked={embedSubs}
                      onChange={(e) => onToggleEmbedSubs(e.target.checked)}
                    />
                    <span>Субтитры ({probe.subtitles.slice(0, 4).join(', ')})</span>
                  </label>
                )}
                <div style={{ display: 'flex', gap: 6, paddingTop: 2 }}>
                  <button type="button" className="argus-btn primary" style={{ flex: 1 }} onClick={onStartProbeDownload}>
                    <ArgusIcon name="libreget" size={12} />
                    <span>Начать загрузку</span>
                  </button>
                  <button type="button" className="argus-btn" onClick={onClearProbe}>
                    Скрыть
                  </button>
                </div>
              </div>
            ) : (
              <div
                style={{
                  padding: 18,
                  borderRadius: 'var(--radius)',
                  border: '1px dashed var(--border)',
                  background: 'var(--bg-surface)',
                  display: 'flex',
                  flexDirection: 'column',
                  gap: 8,
                  textAlign: 'center',
                  color: 'var(--text-dim)',
                  fontSize: 11.8,
                }}
              >
                <ArgusIcon name="info" size={22} />
                <div>
                  Нажмите <strong>«≡»</strong> у любого результата или кнопку ниже, чтобы проанализировать ссылку, выбрать точный формат, битрейт и субтитры.
                </div>
                <button type="button" className="argus-btn xs accent" style={{ alignSelf: 'center' }} onClick={onProbeInputUrl}>
                  Проверить текущий URL
                </button>
              </div>
            )}
          </>
        )}

        {activeTab === 'queue' && (
          <>
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', fontSize: 11.5 }}>
              <span style={{ fontWeight: 600 }}>Живая очередь ({player.queue.length})</span>
              {player.queue.length > 0 && (
                <button type="button" className="argus-btn xs rose" onClick={player.clearQueue}>
                  Очистить
                </button>
              )}
            </div>
            {player.queue.length === 0 ? (
              <div
                style={{
                  padding: 18,
                  borderRadius: 'var(--radius)',
                  border: '1px dashed var(--border)',
                  background: 'var(--bg-surface)',
                  textAlign: 'center',
                  color: 'var(--text-dim)',
                  fontSize: 11.8,
                }}
              >
                Очередь пуста. Запустите любой трек из поиска — соседние добавятся автоматически для Prev/Next.
              </div>
            ) : (
              <div style={{ display: 'flex', flexDirection: 'column', gap: 5 }}>
                {player.queue.map((item, idx) => {
                  const active = idx === player.currentIndex;
                  return (
                    <div
                      key={`${item.id}-${idx}`}
                      onClick={() => void player.playAtIndex(idx)}
                      style={{
                        padding: '6px 8px',
                        borderRadius: 5,
                        border: `1px solid ${active ? 'rgba(var(--accent-rgb), 0.65)' : 'var(--border-soft)'}`,
                        background: active ? 'rgba(var(--accent-rgb), 0.1)' : 'var(--bg-surface)',
                        display: 'flex',
                        alignItems: 'center',
                        gap: 6,
                        cursor: 'pointer',
                      }}
                    >
                      <span className="mono tnum" style={{ fontSize: 10.5, color: active ? 'var(--accent)' : 'var(--text-dim)', minWidth: 16 }}>
                        {active && player.isPlaying ? '♪' : `${idx + 1}`}
                      </span>
                      <div style={{ flex: 1, minWidth: 0 }}>
                        <div
                          style={{
                            fontSize: 11.8,
                            fontWeight: active ? 600 : 500,
                            color: active ? 'var(--accent)' : 'var(--text)',
                            whiteSpace: 'nowrap',
                            overflow: 'hidden',
                            textOverflow: 'ellipsis',
                          }}
                          title={item.title}
                        >
                          {item.title}
                        </div>
                        <div style={{ fontSize: 10.5, color: 'var(--text-muted)', whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
                          {item.subtitle || item.provider || 'LibreGet'}
                          {item.duration_str ? ` · ${item.duration_str}` : item.duration_sec ? ` · ${formatLibreGetTime(item.duration_sec)}` : ''}
                        </div>
                      </div>
                      <div style={{ display: 'inline-flex', alignItems: 'center', gap: 1, flexShrink: 0 }} onClick={(e) => e.stopPropagation()}>
                        <button
                          type="button"
                          className="btn-icon"
                          style={{ width: 18, height: 18 }}
                          disabled={idx === 0}
                          onClick={() => player.moveInQueue(idx, -1)}
                          title="Выше"
                        >
                          <ArgusIcon name="arrow-up" size={10} />
                        </button>
                        <button
                          type="button"
                          className="btn-icon"
                          style={{ width: 18, height: 18 }}
                          disabled={idx === player.queue.length - 1}
                          onClick={() => player.moveInQueue(idx, 1)}
                          title="Ниже"
                        >
                          <ArgusIcon name="arrow-down" size={10} />
                        </button>
                        <button
                          type="button"
                          className="btn-icon rose"
                          style={{ width: 18, height: 18 }}
                          onClick={() => player.removeFromQueue(idx)}
                          title="Убрать из очереди"
                        >
                          <ArgusIcon name="x" size={10} />
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </>
        )}

        {activeTab === 'bridge' && (
          <>
            <div
              style={{
                padding: 10,
                borderRadius: 'var(--radius)',
                background: 'var(--bg-surface)',
                border: '1px solid var(--border)',
                display: 'flex',
                flexDirection: 'column',
                gap: 6,
              }}
            >
              <div style={{ fontWeight: 600, fontSize: 12 }}>Расширение Chrome / Edge / Яндекс / Firefox</div>
              <div style={{ fontSize: 11, color: 'var(--text-muted)', lineHeight: 1.45 }}>
                1. Экспортируйте папку <span className="mono">{bridge?.extension_dir || 'UserData/modules/libreget-extension'}</span>.
                <br />
                2. В <span className="mono">chrome://extensions</span> включите «Режим разработчика» → «Загрузить распакованное».
                <br />
                3. Перехватывает <span className="mono">.m3u8 / .mpd / .mp4</span> на мост <span className="mono">{bridge?.endpoint || 'http://127.0.0.1:18765'}</span>.
              </div>
              <button type="button" className="argus-btn accent" onClick={onExportExtension}>
                <ArgusIcon name="folder" size={12} />
                <span>Экспортировать и открыть папку</span>
              </button>
              <div style={{ display: 'flex', gap: 4, marginTop: 2 }}>
                <input
                  type="text"
                  className="argus-inp"
                  style={{ flex: 1, height: 25 }}
                  value={browserUrl}
                  onChange={(e) => onChangeBrowserUrl(e.target.value)}
                  placeholder="https://..."
                />
                <button type="button" className="argus-btn xs" onClick={onOpenInAppBrowser}>
                  Браузер
                </button>
              </div>
            </div>

            <div
              style={{
                padding: 10,
                borderRadius: 'var(--radius)',
                background: 'var(--bg-surface)',
                border: '1px solid var(--border)',
                display: 'flex',
                flexDirection: 'column',
                gap: 6,
              }}
            >
              <div style={{ fontWeight: 600, fontSize: 12 }}>Импорт Cookies (18+ / приватные сайты)</div>
              <input
                type="text"
                className="argus-inp"
                style={{ width: '100%', height: 26 }}
                value={cookieDomain}
                onChange={(e) => onChangeCookieDomain(e.target.value)}
                placeholder="Домен (vk.com, youtube.com)"
              />
              <textarea
                className="argus-inp"
                rows={3}
                style={{ height: 68, padding: '6px 8px', resize: 'vertical', fontFamily: 'var(--font-mono)', fontSize: 11 }}
                value={cookieText}
                onChange={(e) => onChangeCookieText(e.target.value)}
                placeholder="Netscape (# Netscape HTTP Cookie File...) или Cookie: key=val; ..."
              />
              <button type="button" className="argus-btn accent" onClick={onImportCookies}>
                Сохранить Cookies
              </button>
            </div>
          </>
        )}
      </div>
    </aside>
  );
};
