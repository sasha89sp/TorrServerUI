import React, { useState } from 'react';
import type { AddTorrentPayload, PlaylistRecord } from '../../types/stage3';
import { ArgusIcon } from '../ArgusIcon';

interface AddTorrentModalProps {
  initialLink?: string;
  isTauri: boolean;
  targetEngine?: 'matrix' | 'rqbit';
  playlists?: PlaylistRecord[];
  onSubmit: (payload: AddTorrentPayload) => Promise<void>;
  onPickTorrentFile?: (category: string) => Promise<void>;
  onClose: () => void;
}

export const AddTorrentModal: React.FC<AddTorrentModalProps> = ({
  initialLink = '',
  isTauri,
  targetEngine = 'matrix',
  playlists,
  onSubmit,
  onPickTorrentFile,
  onClose,
}) => {
  const plOptions =
    playlists && playlists.length > 0
      ? playlists.map((p) => p.name)
      : ['Мой', 'Фильмы', 'Сериалы', 'Общее'];
  const [link, setLink] = useState(initialLink);
  const [title, setTitle] = useState('');
  const [category, setCategory] = useState(plOptions[0] || 'Мой');
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  const engineLabel = targetEngine === 'rqbit' ? 'rqbit' : 'MatriX';

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = link.trim();
    if (!trimmed) {
      setErr('Вставьте magnet:-ссылку или 40-символьный infohash.');
      return;
    }
    const isMagnetOrHash = /^magnet:\?/i.test(trimmed) || /^[0-9a-f]{32,40}$/i.test(trimmed) || /^https?:\/\//i.test(trimmed);
    if (!isMagnetOrHash) {
      setErr('Ожидается magnet:?, infohash или http(s)-ссылка на .torrent.');
      return;
    }
    setBusy(true);
    setErr(null);
    try {
      await onSubmit({ link: trimmed, title: title.trim() || undefined, category });
      onClose();
    } catch (error) {
      setErr(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(false);
    }
  };

  const handlePickFile = async () => {
    if (!onPickTorrentFile) return;
    setBusy(true);
    setErr(null);
    try {
      await onPickTorrentFile(category);
      onClose();
    } catch (error) {
      setErr(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="v2-modal" style={{ maxWidth: 520 }} onClick={(e) => e.stopPropagation()}>
        <div className="modal-head">
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <ArgusIcon name="plus" size={15} />
            <strong style={{ fontSize: 13 }}>Добавить раздачу в {engineLabel}</strong>
          </div>
          <button type="button" className="btn-icon" onClick={onClose}>
            <ArgusIcon name="x" size={14} />
          </button>
        </div>

        <form onSubmit={handleSubmit} className="modal-body" style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
          <div style={{ fontSize: 11.4, color: 'var(--text-muted)' }}>
            {isTauri
              ? targetEngine === 'rqbit'
                ? 'Раздача передаётся напрямую во встроенный загрузчик rqbit (127.0.0.1:3030).'
                : 'Раздача передаётся напрямую в TorrServer MatriX (/torrents) и сохраняется в локальной истории SQLite.'
              : 'Режим живого предпросмотра: раздача добавляется в локальный список и историю активности.'}
          </div>

          <label style={{ display: 'flex', flexDirection: 'column', gap: 5, fontSize: 11.8 }}>
            <span>Magnet-ссылка или InfoHash</span>
            <input
              type="text"
              className="argus-inp mono"
              autoFocus
              value={link}
              onChange={(e) => setLink(e.target.value)}
              placeholder="magnet:?xt=urn:btih:... или 40 символов hex"
            />
          </label>

          <div style={{ display: 'grid', gridTemplateColumns: '1fr 160px', gap: 10 }}>
            <label style={{ display: 'flex', flexDirection: 'column', gap: 5, fontSize: 11.8 }}>
              <span>Название (необязательно)</span>
              <input
                type="text"
                className="argus-inp"
                value={title}
                onChange={(e) => setTitle(e.target.value)}
                placeholder="Автоопределение из раздачи"
              />
            </label>

            <label style={{ display: 'flex', flexDirection: 'column', gap: 5, fontSize: 11.8 }}>
              <span>Плейлист</span>
              <select
                className="argus-inp"
                value={category}
                onChange={(e) => setCategory(e.target.value)}
              >
                {plOptions.map((name) => (
                  <option key={name} value={name}>
                    {name}
                  </option>
                ))}
              </select>
            </label>
          </div>

          {err && (
            <div style={{ fontSize: 11.4, color: 'var(--rose)', background: 'rgba(251, 113, 133, 0.1)', padding: '6px 10px', borderRadius: 4 }}>
              {err}
            </div>
          )}

          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 8, marginTop: 4 }}>
            {onPickTorrentFile ? (
              <button type="button" className="argus-btn" onClick={() => void handlePickFile()} disabled={busy}>
                <ArgusIcon name="folder" size={12} /> Выбрать .torrent
              </button>
            ) : (
              <span />
            )}
            <div style={{ display: 'flex', gap: 8 }}>
              <button type="button" className="argus-btn" onClick={onClose} disabled={busy}>
                Отмена
              </button>
              <button type="submit" className="argus-btn primary" disabled={busy}>
                {busy ? 'Добавление…' : `Добавить в ${engineLabel}`}
              </button>
            </div>
          </div>
        </form>
      </div>
    </div>
  );
};
