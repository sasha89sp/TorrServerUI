import React, { useEffect, useState } from 'react';
import { tauriBridge } from '../api/tauriBridge';
import type { P2pMessageRecord } from '../types/stage3';
import { ArgusIcon } from './ArgusIcon';

interface CommunityViewProps {
  onToast: (msg: string) => void;
}

const ROOMS = [
  { id: 'ru', name: 'community-ru', desc: 'Общий чат (только чтение)', count: 42 },
  { id: 'kino', name: 'Кино 4K HDR', desc: 'Рекомендации и раздачи', count: 19 },
  { id: 'music', name: 'Моя волна · FLAC', desc: 'Обмен треками и плейлистами', count: 11 },
];

export const CommunityView: React.FC<CommunityViewProps> = ({ onToast }) => {
  const [roomId, setRoomId] = useState('ru');
  const [messages, setMessages] = useState<P2pMessageRecord[]>([]);
  const [draft, setDraft] = useState('');

  useEffect(() => {
    let alive = true;
    tauriBridge.getP2pMessages().then((list) => {
      if (alive) setMessages(list);
    });
    return () => {
      alive = false;
    };
  }, []);

  const roomMsgs = messages.filter((m) => m.room === roomId);

  const send = async () => {
    const text = draft.trim();
    if (!text) return;
    if (roomId === 'ru') {
      onToast('Комната community-ru работает в режиме только чтения');
      return;
    }
    const created = await tauriBridge.postP2pMessage(
      roomId,
      tauriBridge.isTauri() ? 'Локальный узел' : 'Вы (preview)',
      text
    );
    setMessages((prev) => [...prev, created]);
    setDraft('');
  };

  return (
    <div style={{ flex: 1, minHeight: 0, display: 'flex', flexDirection: 'column', overflow: 'hidden' }}>
      <div className="settings-head-row" style={{ background: 'var(--bg-surface)' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <ArgusIcon name="users" size={15} />
          <strong style={{ fontSize: 13 }}>Сообщество P2P</strong>
          <span className="argus-badge dim">
            {tauriBridge.isTauri() ? 'SQLite WAL · asrx-p2p' : 'asrx-p2p · Preview'}
          </span>
        </div>
        <button type="button" className="argus-btn xs" onClick={() => onToast('Синхронизация каталога FTS5 выполнена')}>
          Обновить каталог
        </button>
      </div>

      <div className="comm-grid">
        <div className="comm-rooms">
          {ROOMS.map((r) => (
            <button
              key={r.id}
              type="button"
              className={`z1-row${roomId === r.id ? ' active' : ''}`}
              style={{ height: 'auto', padding: '7px 8px', alignItems: 'flex-start', flexDirection: 'column', gap: 2 }}
              onClick={() => setRoomId(r.id)}
            >
              <div style={{ display: 'flex', width: '100%', justifyContent: 'space-between', alignItems: 'center' }}>
                <span style={{ fontWeight: 500, fontSize: 12 }}>#{r.name}</span>
                <span className="mono" style={{ fontSize: 10 }}>{r.count}</span>
              </div>
              <span style={{ fontSize: 10.5, color: 'var(--text-dim)' }}>{r.desc}</span>
            </button>
          ))}
        </div>

        <div style={{ display: 'flex', flexDirection: 'column', minHeight: 0 }}>
          <div className="comm-feed">
            {roomMsgs.map((m) => (
              <div key={m.id} className="comm-msg">
                <div style={{ display: 'flex', justifyContent: 'space-between', gap: 10, marginBottom: 3, fontSize: 11 }}>
                  <strong style={{ color: 'var(--accent)' }}>{m.author}</strong>
                  <span className="mono" style={{ color: 'var(--text-dim)' }}>{m.time}</span>
                </div>
                <div style={{ fontSize: 12.2, lineHeight: 1.4 }}>{m.text}</div>
              </div>
            ))}
          </div>

          <div style={{ display: 'flex', gap: 8, padding: '8px 12px', borderTop: '1px solid var(--border)', background: 'var(--bg-surface)' }}>
            <input
              type="text"
              className="argus-inp"
              style={{ flex: 1 }}
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') send();
              }}
              placeholder={roomId === 'ru' ? 'Только чтение (включите другую комнату для отправки)…' : 'Сообщение или ссылка magnet:…'}
            />
            <button type="button" className="argus-btn primary" onClick={send}>
              Отправить
            </button>
          </div>
        </div>
      </div>
    </div>
  );
};
