import React, { useEffect, useState } from 'react';
import { tauriBridge } from '../api/tauriBridge';
import type { P2pMessageRecord } from '../types/stage3';
import { ArgusIcon } from './ArgusIcon';
import { UiBadge } from './primitives/UiBadge';
import { UiButton } from './primitives/UiControl';

interface CommunityViewProps {
  onToast: (msg: string) => void;
}

type RoomKind = 'all' | 'chats' | 'geo' | 'catalogs';
type DrawerTab = 'files' | 'room' | 'bookmarks' | 'p2p' | null;

const ROOMS = [
  { id: 'ru', name: 'community-ru', desc: 'Общий чат (только чтение)', count: 42, kind: 'chats' as const },
  { id: 'kino', name: 'Кино 4K HDR', desc: 'Рекомендации и раздачи', count: 19, kind: 'catalogs' as const },
  { id: 'music', name: 'Моя волна · FLAC', desc: 'Обмен треками и плейлистами', count: 11, kind: 'catalogs' as const },
  { id: 'spb', name: 'Санкт-Петербург', desc: 'Гео-комната', count: 7, kind: 'geo' as const },
];

export const CommunityView: React.FC<CommunityViewProps> = ({ onToast }) => {
  const [roomId, setRoomId] = useState('ru');
  const [roomFilter, setRoomFilter] = useState('');
  const [roomKind, setRoomKind] = useState<RoomKind>('all');
  const [ftsQuery, setFtsQuery] = useState('');
  const [ecoOn, setEcoOn] = useState(true);
  const [drawer, setDrawer] = useState<DrawerTab>('p2p');
  const [p2pTab, setP2pTab] = useState<'net' | 'contacts' | 'diag'>('net');
  const [messages, setMessages] = useState<P2pMessageRecord[]>([]);
  const [draft, setDraft] = useState('');
  const [replyTo, setReplyTo] = useState<string | null>(null);
  const [ticketInput, setTicketInput] = useState('');

  useEffect(() => {
    let alive = true;
    tauriBridge.getP2pMessages().then((list) => {
      if (alive) setMessages(list);
    });
    return () => {
      alive = false;
    };
  }, []);

  const visibleRooms = ROOMS.filter((r) => {
    if (roomKind !== 'all' && r.kind !== roomKind) return false;
    if (roomFilter.trim() && !r.name.toLowerCase().includes(roomFilter.toLowerCase())) return false;
    return true;
  });

  const roomMsgs = messages.filter((m) => {
    if (m.room !== roomId) return false;
    if (ftsQuery.trim() && !m.text.toLowerCase().includes(ftsQuery.toLowerCase())) return false;
    return true;
  });

  const send = async () => {
    const text = draft.trim();
    if (!text) return;
    if (roomId === 'ru') {
      onToast('Комната community-ru работает в режиме только чтения');
      return;
    }
    const prefix = replyTo ? `↪ [${replyTo}] ` : '';
    const created = await tauriBridge.postP2pMessage(
      roomId,
      tauriBridge.isTauri() ? 'Локальный узел' : 'Sasha',
      prefix + text
    );
    setMessages((prev) => [...prev, created]);
    setDraft('');
    setReplyTo(null);
  };

  return (
    <div style={{ flex: 1, minHeight: 0, display: 'flex', flexDirection: 'column', overflow: 'hidden' }}>
      <div className="settings-head-row" style={{ background: 'var(--bg-surface)', gap: 8, flexWrap: 'wrap' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
          <ArgusIcon name="users" size={15} />
          <strong style={{ fontSize: 12.6 }}>Sasha #2dc261f9</strong>
          <UiButton
            size="xs"
            onClick={() => {
              if (navigator.clipboard) void navigator.clipboard.writeText('2dc261f9dfc5');
              onToast('Node ID скопирован');
            }}
          >
            <ArgusIcon name="copy" size={11} />
          </UiButton>
          <UiBadge tone="emerald">Relay-only • 0</UiBadge>
          <UiBadge tone="accent">IP скрыт</UiBadge>
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap' }}>
          <input
            type="text"
            className="argus-inp"
            value={ftsQuery}
            onChange={(e) => setFtsQuery(e.target.value)}
            placeholder="FTS5 поиск…"
            style={{ width: 150, height: 24, fontSize: 11 }}
          />
          {([
            ['files', 'Файлы'],
            ['bookmarks', 'Закладки'],
            ['p2p', 'P2P'],
          ] as const).map(([id, lbl]) => (
            <UiButton key={id} size="xs" variant={drawer === id ? 'accent' : 'default'} onClick={() => setDrawer(drawer === id ? null : id)}>
              {lbl}
            </UiButton>
          ))}
          <UiButton size="xs" variant={ecoOn ? 'default' : 'primary'} onClick={() => setEcoOn((v) => !v)}>
            Еко: {ecoOn ? 'Вкл' : 'Выкл'}
          </UiButton>
        </div>
      </div>

      <div style={{ flex: 1, minHeight: 0, display: 'grid', gridTemplateColumns: drawer ? '220px 1fr 250px' : '220px 1fr', overflow: 'hidden' }}>
        <div className="comm-rooms" style={{ display: 'flex', flexDirection: 'column', gap: 6, padding: 8, overflowY: 'auto' }}>
          <div style={{ display: 'flex', gap: 4 }}>
            <input
              type="text"
              className="argus-inp"
              value={roomFilter}
              onChange={(e) => setRoomFilter(e.target.value)}
              placeholder="Фильтр комнат…"
              style={{ flex: 1, height: 24, fontSize: 10.8 }}
            />
            <UiButton size="xs" onClick={() => onToast('Создание новой комнаты P2P')}>+</UiButton>
          </div>
          <div style={{ display: 'flex', gap: 3, flexWrap: 'wrap' }}>
            {([
              ['all', 'Все'],
              ['chats', 'Чаты'],
              ['geo', 'Гео'],
              ['catalogs', 'Каталоги'],
            ] as const).map(([id, lbl]) => (
              <UiButton key={id} size="xs" variant={roomKind === id ? 'accent' : 'default'} onClick={() => setRoomKind(id)}>
                {lbl}
              </UiButton>
            ))}
          </div>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 3, flex: 1 }}>
            {visibleRooms.map((r) => (
              <button
                key={r.id}
                type="button"
                className={`z1-row${roomId === r.id ? ' active' : ''}`}
                style={{ height: 'auto', padding: '7px 8px', alignItems: 'flex-start', flexDirection: 'column', gap: 2 }}
                onClick={() => setRoomId(r.id)}
              >
                <div style={{ display: 'flex', width: '100%', justifyContent: 'space-between', alignItems: 'center' }}>
                  <span style={{ fontWeight: 500, fontSize: 11.8 }}>#{r.name}</span>
                  <span className="mono" style={{ fontSize: 10 }}>{r.count}</span>
                </div>
                <span style={{ fontSize: 10.2, color: 'var(--text-dim)' }}>{r.desc}</span>
              </button>
            ))}
          </div>
          <UiButton size="xs" onClick={() => onToast('Добавление страны / города (гео-комната)')}>
            + Добавить страну / город
          </UiButton>
        </div>

        <div style={{ display: 'flex', flexDirection: 'column', minHeight: 0, borderRight: drawer ? '1px solid var(--border)' : undefined }}>
          <div className="comm-feed" style={{ flex: 1, overflowY: 'auto' }}>
            {roomMsgs.map((m) => (
              <div key={m.id} className="comm-msg">
                <div style={{ display: 'flex', justifyContent: 'space-between', gap: 10, marginBottom: 3, fontSize: 11 }}>
                  <strong style={{ color: 'var(--accent)' }}>{m.author}</strong>
                  <span className="mono" style={{ color: 'var(--text-dim)' }}>{m.time}</span>
                </div>
                <div style={{ fontSize: 12, lineHeight: 1.4, marginBottom: 5 }}>{m.text}</div>
                <div style={{ display: 'flex', gap: 4, flexWrap: 'wrap', alignItems: 'center' }}>
                  {['👍', '❤️', '😂', '🔥'].map((e) => (
                    <button key={e} type="button" className="argus-btn xs" style={{ padding: '1px 5px' }} onClick={() => onToast(`Реакция ${e} добавлена`)}>
                      {e}
                    </button>
                  ))}
                  <UiButton size="xs" onClick={() => setReplyTo(m.author)}>Ответить</UiButton>
                  <UiButton size="xs" onClick={() => onToast('Сообщение закреплено')}>Закрепить</UiButton>
                  <UiButton
                    size="xs"
                    onClick={() => {
                      if (navigator.clipboard) void navigator.clipboard.writeText(m.text);
                      onToast('Текст скопирован');
                    }}
                  >
                    Копировать
                  </UiButton>
                  {m.text.includes('голос') && (
                    <UiButton size="xs" variant="accent" onClick={() => onToast('Воспроизведение голосового сообщения')}>Слушать</UiButton>
                  )}
                </div>
              </div>
            ))}
          </div>

          {replyTo && (
            <div style={{ padding: '4px 12px', fontSize: 11, color: 'var(--accent)', background: 'var(--bg-input)', display: 'flex', justifyContent: 'space-between', borderTop: '1px solid var(--border-soft)' }}>
              <span>Ответ для: {replyTo}</span>
              <button type="button" style={{ background: 'none', border: 'none', color: 'inherit', cursor: 'pointer' }} onClick={() => setReplyTo(null)}>×</button>
            </div>
          )}

          <div style={{ display: 'flex', gap: 6, padding: '8px 12px', borderTop: '1px solid var(--border)', background: 'var(--bg-surface)' }}>
            <UiButton size="xs" onClick={() => onToast('Прикрепить файл (iroh FileTicket)')} title="Прикрепить">
              <ArgusIcon name="plus" size={12} />
            </UiButton>
            <UiButton size="xs" onClick={() => onToast('Запись голосового сообщения')} title="Голос">
              🎤
            </UiButton>
            <input
              type="text"
              className="argus-inp"
              style={{ flex: 1 }}
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') void send();
              }}
              placeholder={roomId === 'ru' ? 'Только чтение…' : 'Сообщение или ссылка magnet:…'}
            />
            <UiButton variant="primary" size="xs" onClick={() => void send()}>Отправить</UiButton>
          </div>
        </div>

        {drawer && (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 8, padding: 10, background: 'var(--bg-surface)', overflowY: 'auto', fontSize: 11.2 }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
              <strong>
                {drawer === 'files' ? 'Файлы (iroh ticket)' : drawer === 'bookmarks' ? 'Закладки' : 'Панель P2P'}
              </strong>
              <button type="button" className="btn-icon" onClick={() => setDrawer(null)}><ArgusIcon name="x" size={12} /></button>
            </div>

            {drawer === 'files' && (
              <>
                <UiButton size="xs" variant="primary" onClick={() => onToast('Создан FileTicket для передачи файла P2P')}>Отправить файл</UiButton>
                <input
                  type="text"
                  className="argus-inp mono"
                  value={ticketInput}
                  onChange={(e) => setTicketInput(e.target.value)}
                  placeholder="Вставьте iroh FileTicket…"
                  style={{ fontSize: 10.6 }}
                />
                <UiButton size="xs" onClick={() => { onToast('Получение файла по тикету запущено'); setTicketInput(''); }}>Получить по тикету</UiButton>
              </>
            )}

            {drawer === 'bookmarks' && (
              <div style={{ color: 'var(--text-muted)', lineHeight: 1.45 }}>
                Сохранённые magnet-ссылки и сообщения с меткой «Закреплено» отображаются здесь (SQLite FTS5).
              </div>
            )}

            {drawer === 'p2p' && (
              <>
                <div style={{ display: 'flex', gap: 4 }}>
                  <UiButton size="xs" variant={p2pTab === 'net' ? 'accent' : 'default'} onClick={() => setP2pTab('net')}>Сеть</UiButton>
                  <UiButton size="xs" variant={p2pTab === 'contacts' ? 'accent' : 'default'} onClick={() => setP2pTab('contacts')}>Контакты</UiButton>
                  <UiButton size="xs" variant={p2pTab === 'diag' ? 'accent' : 'default'} onClick={() => setP2pTab('diag')}>Диагн.</UiButton>
                </div>
                {p2pTab === 'net' && (
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 6, color: 'var(--text-muted)' }}>
                    <div>Режим: <strong style={{ color: 'var(--emerald)' }}>Relay-only</strong></div>
                    <div>Репозиторий: <span className="mono">sasha89sp/TorrServerUI</span></div>
                    <UiButton size="xs" onClick={() => onToast('Обновление bootstrap.json выполнено')}>Обновить bootstrap</UiButton>
                  </div>
                )}
                {p2pTab === 'contacts' && (
                  <div style={{ color: 'var(--text-muted)' }}>Контактов пока нет. Добавьте Node ID собеседника.</div>
                )}
                {p2pTab === 'diag' && (
                  <div className="mono" style={{ fontSize: 10.4, color: 'var(--text-dim)', lineHeight: 1.5 }}>
                    iroh: 0 peers<br />
                    mDNS: active<br />
                    chat.db: 152 KB (WAL)<br />
                    blobs: 78 KB
                  </div>
                )}
              </>
            )}
          </div>
        )}
      </div>
    </div>
  );
};
