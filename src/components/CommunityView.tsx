import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { modulesExtBridge } from '../api/modulesExtBridge';
import {
  parityBridge,
  type P2pDaemonStatus,
  type StorageCategoryItem,
} from '../api/parityBridge';
import { tauriBridge } from '../api/tauriBridge';
import type { P2pSettings } from '../types/modules567';
import type { P2pMessageRecord } from '../types/stage3';
import { ArgusIcon } from './ArgusIcon';
import { readTabState, writeTabState } from '../utils/tabStateStore';
import { UiBadge } from './primitives/UiBadge';
import { UiButton } from './primitives/UiControl';
import { GaugeTile, MetricTile } from './workspace/TopStatusWidgets';

const P2P_STACK_MODULES: [string, string][] = [
  ['iroh (QUIC)', 'P2P Direct / Relay'],
  ['iroh-gossip', 'Децентрализованные комнаты'],
  ['ChaCha20 + Ed25519', 'E2E шифрование и ключи'],
  ['Argon2 + BIP-39', 'Сид-фраза / профиль'],
  ['SQLite WAL', 'Локальный архив чата'],
  ['BLAKE3 + zstd', 'FileTicket и сжатие'],
  ['asrx-p2p (:17890)', 'Локальный сайдкар-демон'],
];

interface CommunityViewProps {
  onToast: (msg: string) => void;
  onOpenP2pSettings?: () => void;
}

type RoomKind = 'all' | 'chats' | 'geo' | 'catalogs';
type DrawerTab = 'files' | 'bookmarks' | 'p2p' | null;

interface CommunityRoom {
  id: string;
  name: string;
  desc: string;
  kind: Exclude<RoomKind, 'all'>;
  readOnly?: boolean;
}

const DEFAULT_ROOMS: CommunityRoom[] = [
  { id: 'ru', name: 'community-ru', desc: 'Общий канал (только чтение)', kind: 'chats', readOnly: true },
  { id: 'kino', name: 'Кино 4K HDR', desc: 'Рекомендации и раздачи', kind: 'catalogs' },
  { id: 'music', name: 'Моя волна · FLAC', desc: 'Обмен треками и плейлистами', kind: 'catalogs' },
  { id: 'spb', name: 'Санкт-Петербург', desc: 'Гео-комната', kind: 'geo' },
];

const LS_ROOMS = 'asrx.p2p.custom_rooms.v1';
const LS_PINS = 'asrx.p2p.pinned_ids.v1';
const LS_REACTIONS = 'asrx.p2p.reactions.v1';
const REACTION_EMOJIS = ['👍', '❤️', '😂', '🔥'];

function loadJson<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    return raw ? (JSON.parse(raw) as T) : fallback;
  } catch {
    return fallback;
  }
}

export const CommunityView: React.FC<CommunityViewProps> = ({
  onToast,
  onOpenP2pSettings,
}) => {
  const rootRef = useRef<HTMLDivElement | null>(null);
  const feedRef = useRef<HTMLDivElement | null>(null);
  const [narrow, setNarrow] = useState(false);

  const [customRooms, setCustomRooms] = useState<CommunityRoom[]>(() =>
    loadJson<CommunityRoom[]>(LS_ROOMS, [])
  );
  const [pinnedIds, setPinnedIds] = useState<number[]>(() =>
    loadJson<number[]>(LS_PINS, [])
  );
  const [reactions, setReactions] = useState<Record<string, Record<string, number>>>(() =>
    loadJson<Record<string, Record<string, number>>>(LS_REACTIONS, {})
  );

  const initState = useMemo(
    () =>
      readTabState('community', {
        roomId: 'ru',
        roomFilter: '',
        roomKind: 'all' as RoomKind,
        searchQuery: '',
        drawer: 'p2p' as DrawerTab,
        p2pTab: 'net' as 'net' | 'contacts' | 'diag',
        draft: '',
      }),
    []
  );
  const [roomId, setRoomId] = useState(initState.roomId);
  const [roomFilter, setRoomFilter] = useState(initState.roomFilter);
  const [roomKind, setRoomKind] = useState<RoomKind>(initState.roomKind);
  const [searchQuery, setSearchQuery] = useState(initState.searchQuery);
  const [drawer, setDrawer] = useState<DrawerTab>(initState.drawer);
  const [p2pTab, setP2pTab] = useState<'net' | 'contacts' | 'diag'>(initState.p2pTab);
  const [openMsgMenuId, setOpenMsgMenuId] = useState<number | null>(null);

  const [messages, setMessages] = useState<P2pMessageRecord[]>([]);
  const [draft, setDraft] = useState(initState.draft);

  useEffect(() => {
    writeTabState('community', { roomId, roomFilter, roomKind, searchQuery, drawer, p2pTab, draft });
  }, [roomId, roomFilter, roomKind, searchQuery, drawer, p2pTab, draft]);
  const [replyTo, setReplyTo] = useState<string | null>(null);
  const [ticketInput, setTicketInput] = useState('');
  const [filePathInput, setFilePathInput] = useState('');
  const [lastEventSeq, setLastEventSeq] = useState(0);
  const [addingRoomKind, setAddingRoomKind] = useState<'chats' | 'geo' | null>(null);
  const [newRoomName, setNewRoomName] = useState('');

  const [p2pCfg, setP2pCfg] = useState<P2pSettings | null>(null);
  const [daemon, setDaemon] = useState<P2pDaemonStatus | null>(null);
  const [storageCats, setStorageCats] = useState<StorageCategoryItem[]>([]);
  const [busyToggle, setBusyToggle] = useState(false);
  const [sending, setSending] = useState(false);

  const isTauri = tauriBridge.isTauri();

  const refreshDaemon = useCallback(async () => {
    if (!isTauri) return;
    try {
      const st = await parityBridge.getP2pDaemonStatus(17890);
      if (st) setDaemon(st);
    } catch {
      setDaemon({ online: false, endpoint: 'http://127.0.0.1:17890', peers_count: 0, node_id: '' });
    }
  }, [isTauri]);

  useEffect(() => {
    const el = rootRef.current;
    if (!el) return;
    const ro = new ResizeObserver((entries) => {
      for (const entry of entries) setNarrow(entry.contentRect.width < 820);
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    let alive = true;
    void tauriBridge.getP2pMessages().then((list) => {
      if (alive) setMessages(list);
    });
    void modulesExtBridge.loadP2pConfig().then((cfg) => {
      if (alive && cfg) setP2pCfg(cfg);
    }).catch(() => undefined);
    if (isTauri) {
      void refreshDaemon();
      void parityBridge.scanStorageCategories().then((cats) => {
        if (alive) setStorageCats(cats);
      }).catch(() => undefined);
      const timer = window.setInterval(() => {
        if (!document.hidden) void refreshDaemon();
      }, 12000);
      return () => {
        alive = false;
        window.clearInterval(timer);
      };
    }
    return () => {
      alive = false;
    };
  }, [isTauri, refreshDaemon]);

  // Poll incoming P2P events from asrx-p2p daemon when online.
  useEffect(() => {
    if (!isTauri || !daemon?.online) return;
    let alive = true;
    const poll = () => {
      if (document.hidden) return;
      void parityBridge
        .fetchP2pDaemonEvents(lastEventSeq, 17890)
        .then((res) => {
          if (!alive || !res) return;
          if (typeof res.next_seq === 'number' && res.next_seq > lastEventSeq) {
            setLastEventSeq(res.next_seq);
          }
          for (const item of res.events || []) {
            const ev = item.event as { event?: string; data?: Record<string, unknown> };
            if (ev?.event === 'file_ticket_ready' && typeof ev.data?.ticket === 'string') {
              navigator.clipboard?.writeText(ev.data.ticket).catch(() => undefined);
              onToast('FileTicket готов и скопирован в буфер обмена');
            }
            if (ev?.event === 'message_received' && ev.data && typeof ev.data.text === 'string') {
              const r = String(ev.data.room_id || ev.data.chat_id || roomId);
              const author = String(ev.data.author || ev.data.sender || 'peer');
              void tauriBridge.postP2pMessage(r, author, ev.data.text).then((saved) => {
                if (alive) setMessages((prev) => [...prev, saved]);
              }).catch(() => undefined);
            }
          }
        })
        .catch(() => undefined);
    };
    const id = window.setInterval(poll, 4500);
    return () => {
      alive = false;
      window.clearInterval(id);
    };
  }, [isTauri, daemon?.online, lastEventSeq, onToast, roomId]);

  useEffect(() => {
    setReplyTo(null);
    setOpenMsgMenuId(null);
  }, [roomId]);

  useEffect(() => {
    if (openMsgMenuId === null) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpenMsgMenuId(null);
    };
    const onDown = () => setOpenMsgMenuId(null);
    window.addEventListener('keydown', onKey);
    window.addEventListener('mousedown', onDown);
    return () => {
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('mousedown', onDown);
    };
  }, [openMsgMenuId]);

  useEffect(() => {
    if (feedRef.current) {
      feedRef.current.scrollTop = feedRef.current.scrollHeight;
    }
  }, [messages.length, roomId]);

  const allRooms = useMemo(() => [...DEFAULT_ROOMS, ...customRooms], [customRooms]);
  const activeRoom = useMemo(
    () => allRooms.find((r) => r.id === roomId) || DEFAULT_ROOMS[0],
    [allRooms, roomId]
  );

  const visibleRooms = useMemo(
    () =>
      allRooms.filter((r) => {
        if (roomKind !== 'all' && r.kind !== roomKind) return false;
        if (roomFilter.trim() && !r.name.toLowerCase().includes(roomFilter.toLowerCase())) return false;
        return true;
      }),
    [allRooms, roomFilter, roomKind]
  );

  const roomMsgCounts = useMemo(() => {
    const map: Record<string, number> = {};
    for (const m of messages) map[m.room] = (map[m.room] || 0) + 1;
    return map;
  }, [messages]);

  const roomMsgs = useMemo(
    () =>
      messages.filter((m) => {
        if (m.room !== roomId) return false;
        if (searchQuery.trim() && !m.text.toLowerCase().includes(searchQuery.toLowerCase()) && !m.author.toLowerCase().includes(searchQuery.toLowerCase())) {
          return false;
        }
        return true;
      }),
    [messages, roomId, searchQuery]
  );

  const pinnedMessages = useMemo(
    () => messages.filter((m) => pinnedIds.includes(m.id)),
    [messages, pinnedIds]
  );

  const nodeIdFull = daemon?.node_id?.trim() || '';
  const nodeIdShort = nodeIdFull ? nodeIdFull.slice(0, 8) : 'offline';
  const displayName = p2pCfg?.display_name?.trim() || (isTauri ? 'Локальный узел' : 'Предпросмотр');
  const relayOnly = p2pCfg?.relay_only ?? false;
  const bootstrapRepo = p2pCfg?.bootstrap_repo?.trim() || 'sasha89sp/TorrServerUI';
  const daemonOnline = Boolean(daemon?.online);
  const peersCount = daemon?.peers_count ?? 0;

  const toggleEcoDaemon = async () => {
    if (!isTauri) {
      onToast('Управление сайдкаром asrx-p2p доступно в Tauri v2');
      return;
    }
    setBusyToggle(true);
    try {
      if (daemonOnline) {
        await tauriBridge.stopSidecar('asrx_p2p');
        if (p2pCfg) {
          const next = await modulesExtBridge.saveP2pConfig({ ...p2pCfg, enabled: false });
          setP2pCfg(next);
        }
        onToast('P2P-демон остановлен (Эко-режим: 0 МБ ОЗУ)');
      } else {
        await tauriBridge.startSidecar('asrx_p2p');
        if (p2pCfg) {
          const next = await modulesExtBridge.saveP2pConfig({ ...p2pCfg, enabled: true });
          setP2pCfg(next);
        }
        onToast('Запуск P2P-демона asrx-p2p…');
      }
      window.setTimeout(() => void refreshDaemon(), 900);
    } catch (err) {
      onToast(`asrx-p2p: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setBusyToggle(false);
    }
  };

  const handleCreateRoom = () => {
    const clean = newRoomName.trim();
    if (!clean || !addingRoomKind) return;
    const id = `${addingRoomKind}-${Date.now().toString(36)}`;
    const room: CommunityRoom = {
      id,
      name: clean,
      desc: addingRoomKind === 'geo' ? 'Гео-комната (локально)' : 'Пользовательский чат (локально)',
      kind: addingRoomKind,
    };
    const next = [...customRooms, room];
    setCustomRooms(next);
    localStorage.setItem(LS_ROOMS, JSON.stringify(next));
    setRoomId(id);
    setNewRoomName('');
    setAddingRoomKind(null);
    onToast(`Создана комната «#${clean}»`);
  };

  const togglePin = (id: number) => {
    const exists = pinnedIds.includes(id);
    const next = exists ? pinnedIds.filter((x) => x !== id) : [...pinnedIds, id];
    setPinnedIds(next);
    localStorage.setItem(LS_PINS, JSON.stringify(next));
    onToast(exists ? 'Убрано из закладок' : 'Закреплено (добавлено в «Закладки»)');
  };

  const addReaction = (msgId: number, emoji: string) => {
    const key = String(msgId);
    const cur = reactions[key] || {};
    const nextMap = { ...reactions, [key]: { ...cur, [emoji]: (cur[emoji] || 0) + 1 } };
    setReactions(nextMap);
    localStorage.setItem(LS_REACTIONS, JSON.stringify(nextMap));
  };

  const send = async () => {
    const text = draft.trim();
    if (!text || activeRoom.readOnly || sending) return;
    setSending(true);
    try {
      const prefix = replyTo ? `↪ [${replyTo}] ` : '';
      const payload = prefix + text;
      const created = await tauriBridge.postP2pMessage(roomId, displayName, payload);
      setMessages((prev) => [...prev, created]);
      setDraft('');
      setReplyTo(null);
      if (isTauri && daemonOnline) {
        await parityBridge.sendP2pDaemonMessage(roomId, payload, 17890).catch((err) => {
          onToast(`Сохранено локально (демон P2P: ${err instanceof Error ? err.message : String(err)})`);
        });
      }
    } catch (err) {
      onToast(`Ошибка отправки: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setSending(false);
    }
  };

  const dbCat = storageCats.find((c) => c.id.includes('db') || c.label.toLowerCase().includes('баз'));
  const cacheCat = storageCats.find((c) => c.id.includes('cache') || c.label.toLowerCase().includes('кэш'));
  const dbBytesTotal = (daemon?.chat_db_bytes || 0) + (daemon?.blobs_bytes || 0);
  const dbSizeLabel =
    dbBytesTotal > 0
      ? dbBytesTotal >= 1024 * 1024
        ? `${(dbBytesTotal / (1024 * 1024)).toFixed(1)} МБ`
        : `${Math.round(dbBytesTotal / 1024)} КБ`
      : dbCat?.size_text || '—';
  const dbGaugePct = dbBytesTotal > 0 ? Math.min(100, (dbBytesTotal / (5 * 1024 * 1024)) * 100) : 0;

  return (
    <div ref={rootRef} style={{ flex: 1, minHeight: 0, display: 'flex', overflow: 'hidden', background: 'var(--bg-table)' }}>
      {/* CENTER COLUMN: thin module strip -> 62px status bar -> compact toolbar -> rooms + chat */}
      <div style={{ flex: 1, minWidth: 0, display: 'flex', flexDirection: 'column', minHeight: 0, overflow: 'hidden' }}>
        {/* 1. Thin info line showing room + real P2P module stack */}
        <div
          style={{
            minHeight: 30,
            padding: '4px 12px',
            background: 'var(--bg-chrome)',
            borderBottom: '1px solid var(--border-soft)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 8,
            flexWrap: 'wrap',
            flexShrink: 0,
            fontSize: 11.4,
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
            <ArgusIcon name="users" size={14} />
            <strong style={{ color: 'var(--text)', fontSize: 12 }}>Сообщество</strong>
            <span style={{ color: 'var(--text-dim)' }}>→</span>
            <span style={{ color: 'var(--accent)', fontWeight: 600, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
              #{activeRoom.name}
            </span>
            {relayOnly && <UiBadge tone="accent">IP скрыт</UiBadge>}
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexWrap: 'wrap' }}>
            {['iroh QUIC', 'gossip', 'E2E', 'SQLite WAL', 'BLAKE3'].map((chip) => (
              <span
                key={chip}
                className="mono"
                style={{
                  fontSize: 9.8,
                  padding: '1px 5px',
                  borderRadius: 4,
                  border: '1px solid var(--border-soft)',
                  background: 'var(--bg-surface)',
                  color: 'var(--text-muted)',
                  whiteSpace: 'nowrap',
                }}
              >
                {chip}
              </span>
            ))}
          </div>
        </div>

        {/* 2. Unified 62px Status Bar (.z4-bar) */}
        <div
          className="z4-bar"
          style={{
            height: 62,
            minHeight: 62,
            padding: '5px 10px',
            gap: 6,
            alignItems: 'center',
            overflowX: 'auto',
            overflowY: 'hidden',
          }}
        >
          <MetricTile
            label="Демон P2P"
            value={daemonOnline ? (relayOnly ? 'Relay' : 'Онлайн') : 'Офлайн'}
            tone={daemonOnline ? 'emerald' : 'default'}
          />
          <button
            type="button"
            style={{ background: 'transparent', border: 'none', padding: 0, cursor: nodeIdFull ? 'pointer' : 'default', textAlign: 'left', flexShrink: 0 }}
            onClick={() => {
              if (!nodeIdFull) return;
              navigator.clipboard?.writeText(nodeIdFull).catch(() => undefined);
              onToast('Node ID скопирован');
            }}
            title={nodeIdFull ? `Копировать полный Node ID: ${nodeIdFull}` : 'Node ID узла'}
          >
            <MetricTile label="Узел (копир.)" value={`#${nodeIdShort}`} tone="accent" />
          </button>
          <MetricTile label="Пиры" value={`${peersCount}`} tone={peersCount > 0 ? 'emerald' : 'default'} />
          <MetricTile label="Комнаты" value={`${allRooms.length}`} />
          <GaugeTile label="База / Blobs" value={dbSizeLabel} pct={dbGaugePct} color="var(--accent)" />
          <button
            type="button"
            disabled={busyToggle}
            style={{ background: 'transparent', border: 'none', padding: 0, cursor: 'pointer', textAlign: 'left', flexShrink: 0 }}
            onClick={() => void toggleEcoDaemon()}
            title="Включить / выключить фоновый демон asrx-p2p.exe"
          >
            <MetricTile
              label="Эко-режим"
              value={busyToggle ? '…' : daemonOnline ? 'Активен' : 'Сон (Эко)'}
              tone={daemonOnline ? 'emerald' : 'amber'}
            />
          </button>
        </div>

        {/* 3. Compact Toolbar */}
        <div
          style={{
            padding: '5px 10px',
            background: 'var(--bg-surface)',
            borderBottom: '1px solid var(--border)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 6,
            flexWrap: 'wrap',
            flexShrink: 0,
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: 5, fontSize: 11.2, color: 'var(--text-muted)' }}>
            <strong style={{ color: 'var(--text)' }}>{displayName}</strong>
            <span>· {daemonOnline ? `${relayOnly ? 'Relay-only' : 'Direct/Relay'} • ${peersCount} пир.` : 'P2P выкл.'}</span>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap' }}>
            <input
              type="text"
              className="argus-inp"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder="Поиск по сообщениям…"
              style={{ width: narrow ? 120 : 175, height: 25, fontSize: 11.2 }}
            />
            {([
              ['files', 'Файлы'],
              ['bookmarks', `Закладки${pinnedMessages.length ? ` (${pinnedMessages.length})` : ''}`],
              ['p2p', 'P2P'],
            ] as const).map(([id, lbl]) => (
              <UiButton key={id} size="xs" variant={drawer === id ? 'accent' : 'default'} onClick={() => setDrawer(drawer === id ? null : id)}>
                {lbl}
              </UiButton>
            ))}
          </div>
        </div>

        {/* 4. Rooms + Chat Feed */}
        <div
          style={{
            flex: 1,
            minHeight: 0,
            display: 'grid',
            gridTemplateColumns: narrow ? '1fr' : '210px 1fr',
            overflow: 'hidden',
          }}
        >
          {/* Left Rooms List (hidden when narrow) */}
          {!narrow && (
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
              <UiButton size="xs" onClick={() => setAddingRoomKind(addingRoomKind === 'chats' ? null : 'chats')} title="Создать комнату">
                <ArgusIcon name="plus" size={11} />
              </UiButton>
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
            {addingRoomKind && (
              <div style={{ display: 'flex', gap: 4 }}>
                <input
                  type="text"
                  className="argus-inp"
                  autoFocus
                  value={newRoomName}
                  onChange={(e) => setNewRoomName(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') handleCreateRoom();
                    if (e.key === 'Escape') setAddingRoomKind(null);
                  }}
                  placeholder={addingRoomKind === 'geo' ? 'Город / страна…' : 'Название комнаты…'}
                  style={{ flex: 1, height: 24, fontSize: 10.8 }}
                />
                <UiButton size="xs" variant="primary" onClick={handleCreateRoom}>OK</UiButton>
              </div>
            )}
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
                    <span className="mono" style={{ fontSize: 10 }}>{roomMsgCounts[r.id] || 0}</span>
                  </div>
                  <span style={{ fontSize: 10.2, color: 'var(--text-dim)' }}>{r.desc}</span>
                </button>
              ))}
            </div>
            <UiButton size="xs" onClick={() => setAddingRoomKind(addingRoomKind === 'geo' ? null : 'geo')}>
              + Добавить страну / город
            </UiButton>
          </div>
        )}

        {/* Center Chat Feed */}
        <div style={{ display: 'flex', flexDirection: 'column', minHeight: 0, borderRight: drawer ? '1px solid var(--border)' : undefined }}>
          {/* Active Room Header */}
          <div style={{ padding: '6px 12px', borderBottom: '1px solid var(--border-soft)', background: 'var(--bg-surface)', display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 7, minWidth: 0 }}>
              {narrow && (
                <select
                  className="argus-inp"
                  value={roomId}
                  onChange={(e) => setRoomId(e.target.value)}
                  style={{ height: 22, fontSize: 11, padding: '0 4px' }}
                >
                  {allRooms.map((r) => (
                    <option key={r.id} value={r.id}>#{r.name}</option>
                  ))}
                </select>
              )}
              <strong style={{ fontSize: 12 }}>#{activeRoom.name}</strong>
              <span style={{ fontSize: 10.8, color: 'var(--text-dim)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                {activeRoom.desc}
              </span>
            </div>
            <UiBadge tone={activeRoom.readOnly ? 'default' : 'accent'}>
              {activeRoom.readOnly ? 'Только чтение' : `${roomMsgs.length} сообщ.`}
            </UiBadge>
          </div>

          <div ref={feedRef} className="comm-feed" style={{ flex: 1, overflowY: 'auto' }}>
            {roomMsgs.length === 0 ? (
              <div style={{ padding: '32px 18px', textAlign: 'center', color: 'var(--text-dim)', fontSize: 11.6, lineHeight: 1.55 }}>
                {searchQuery.trim()
                  ? `По запросу «${searchQuery.trim()}» ничего не найдено.`
                  : activeRoom.readOnly
                    ? 'В канале пока нет сообщений.'
                    : `В комнате #${activeRoom.name} пока пусто. Напишите первое сообщение ниже.`}
              </div>
            ) : (
              roomMsgs.map((m) => {
                const msgReacts = reactions[String(m.id)] || {};
                const reactEntries = Object.entries(msgReacts).filter(([, c]) => c > 0);
                const isPinned = pinnedIds.includes(m.id);
                return (
                  <div key={m.id} className="comm-msg" style={{ position: 'relative' }}>
                    <div style={{ display: 'flex', justifyContent: 'space-between', gap: 10, marginBottom: 3, fontSize: 11 }}>
                      <strong style={{ color: 'var(--accent)' }}>
                        {m.author} {isPinned && <span style={{ color: 'var(--amber)', fontSize: 10 }}>· Закреплено</span>}
                      </strong>
                      <span className="mono" style={{ color: 'var(--text-dim)' }}>{m.time}</span>
                    </div>
                    <div style={{ fontSize: 12, lineHeight: 1.4, marginBottom: 6 }}>{m.text}</div>
                    <div style={{ display: 'flex', gap: 5, flexWrap: 'wrap', alignItems: 'center' }}>
                      {reactEntries.map(([emoji, cnt]) => (
                        <button key={emoji} type="button" className="argus-btn xs" style={{ padding: '1px 5px' }} onClick={() => addReaction(m.id, emoji)}>
                          {emoji} {cnt}
                        </button>
                      ))}
                      {!activeRoom.readOnly && (
                        <UiButton size="xs" onClick={() => setReplyTo(m.author)}>Ответить</UiButton>
                      )}
                      <div style={{ position: 'relative' }} onMouseDown={(e) => e.stopPropagation()}>
                        <UiButton
                          size="xs"
                          onClick={() => setOpenMsgMenuId(openMsgMenuId === m.id ? null : m.id)}
                          title="Реакции и действия"
                        >
                          <ArgusIcon name="more" size={11} />
                        </UiButton>
                        {openMsgMenuId === m.id && (
                          <div className="vt-ctx-menu" style={{ position: 'absolute', left: 0, top: 'calc(100% + 4px)', minWidth: 185, zIndex: 50 }}>
                            <div style={{ display: 'flex', gap: 3, padding: '4px 6px' }}>
                              {REACTION_EMOJIS.map((emoji) => (
                                <button
                                  key={emoji}
                                  type="button"
                                  className="argus-btn xs"
                                  style={{ flex: 1, justifyContent: 'center', padding: '2px 0' }}
                                  onClick={() => {
                                    addReaction(m.id, emoji);
                                    setOpenMsgMenuId(null);
                                  }}
                                >
                                  {emoji}
                                </button>
                              ))}
                            </div>
                            <div className="vt-ctx-sep" />
                            <button type="button" className="vt-ctx-item" onClick={() => { togglePin(m.id); setOpenMsgMenuId(null); }}>
                              <ArgusIcon name="pin" size={12} /> {isPinned ? 'Открепить' : 'Закрепить в закладки'}
                            </button>
                            <button
                              type="button"
                              className="vt-ctx-item"
                              onClick={() => {
                                navigator.clipboard?.writeText(m.text).catch(() => undefined);
                                onToast('Текст скопирован');
                                setOpenMsgMenuId(null);
                              }}
                            >
                              <ArgusIcon name="copy" size={12} /> Копировать текст
                            </button>
                          </div>
                        )}
                      </div>
                    </div>
                  </div>
                );
              })
            )}
          </div>

          {replyTo && (
            <div style={{ padding: '4px 12px', fontSize: 11, color: 'var(--accent)', background: 'var(--bg-input)', display: 'flex', justifyContent: 'space-between', borderTop: '1px solid var(--border-soft)' }}>
              <span>Ответ для: {replyTo}</span>
              <button type="button" style={{ background: 'none', border: 'none', color: 'inherit', cursor: 'pointer' }} onClick={() => setReplyTo(null)}>×</button>
            </div>
          )}

          <div style={{ display: 'flex', gap: 6, padding: '8px 12px', borderTop: '1px solid var(--border)', background: 'var(--bg-surface)' }}>
            <UiButton
              size="xs"
              disabled={Boolean(activeRoom.readOnly)}
              onClick={() => setDrawer('files')}
              title="Файлы (iroh FileTicket)"
            >
              <ArgusIcon name="plus" size={12} />
            </UiButton>
            <UiButton
              size="xs"
              disabled={Boolean(activeRoom.readOnly)}
              onClick={() => onToast('Голосовые сообщения станут доступны после подключения WebRTC/iroh-аудио')}
              title="Голосовое сообщение"
            >
              <ArgusIcon name="mic" size={12} />
            </UiButton>
            <input
              type="text"
              className="argus-inp"
              disabled={Boolean(activeRoom.readOnly)}
              style={{ flex: 1 }}
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') void send();
              }}
              placeholder={activeRoom.readOnly ? 'Канал доступен только для чтения' : 'Сообщение или ссылка magnet:…'}
            />
            <UiButton variant="primary" size="xs" disabled={Boolean(activeRoom.readOnly) || !draft.trim() || sending} onClick={() => void send()}>
              <ArgusIcon name="send" size={11} /> Отправить
            </UiButton>
          </div>
        </div>
        </div>
      </div>

      {/* FULL-HEIGHT RIGHT PANEL (from very top to very bottom) */}
      {drawer && (
        <aside
          style={{
            width: narrow ? 236 : 284,
            minWidth: 220,
            maxWidth: '100vw',
            flexShrink: 0,
            display: 'flex',
            flexDirection: 'column',
            gap: 8,
            padding: 10,
            background: 'var(--bg-chrome)',
            borderLeft: '1px solid var(--border)',
            overflowY: 'auto',
            fontSize: 11.2,
          }}
        >
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
              <strong>
                {drawer === 'files' ? 'Файлы (iroh)' : drawer === 'bookmarks' ? `Закладки (${pinnedMessages.length})` : 'Панель P2P'}
              </strong>
              <button type="button" className="btn-icon" onClick={() => setDrawer(null)}><ArgusIcon name="x" size={12} /></button>
            </div>

            {drawer === 'files' && (
              <>
                <div style={{ color: 'var(--text-dim)', fontSize: 10.6, lineHeight: 1.45 }}>
                  Передача файлов по `FileTicket` через демон `asrx-p2p`.
                </div>
                <input
                  type="text"
                  className="argus-inp mono"
                  value={filePathInput}
                  onChange={(e) => setFilePathInput(e.target.value)}
                  placeholder="Путь к файлу для отправки…"
                  style={{ fontSize: 10.6 }}
                />
                <UiButton
                  size="xs"
                  variant="primary"
                  disabled={!daemonOnline || !filePathInput.trim()}
                  onClick={async () => {
                    try {
                      await parityBridge.sendP2pDaemonCommand({
                        cmd: 'create_file_ticket',
                        data: { path: filePathInput.trim(), mandatory_kind: null },
                      });
                      onToast('Запрос создания FileTicket отправлен в asrx-p2p');
                      setFilePathInput('');
                    } catch (err) {
                      onToast(`Ошибка FileTicket: ${err instanceof Error ? err.message : String(err)}`);
                    }
                  }}
                >
                  Создать FileTicket
                </UiButton>
                <input
                  type="text"
                  className="argus-inp mono"
                  value={ticketInput}
                  onChange={(e) => setTicketInput(e.target.value)}
                  placeholder="Вставьте iroh FileTicket…"
                  style={{ fontSize: 10.6 }}
                />
                <UiButton
                  size="xs"
                  disabled={!daemonOnline || !ticketInput.trim()}
                  onClick={async () => {
                    try {
                      await parityBridge.sendP2pDaemonCommand({
                        cmd: 'download_by_ticket',
                        data: { ticket: ticketInput.trim(), dest_dir: null },
                      });
                      onToast('Загрузка по FileTicket запущена в asrx-p2p');
                      setTicketInput('');
                    } catch (err) {
                      onToast(`Ошибка загрузки: ${err instanceof Error ? err.message : String(err)}`);
                    }
                  }}
                >
                  Получить по тикету
                </UiButton>
              </>
            )}

            {drawer === 'bookmarks' && (
              pinnedMessages.length === 0 ? (
                <div style={{ color: 'var(--text-muted)', lineHeight: 1.45 }}>
                  Закреплённых сообщений пока нет. Откройте меню «⋯» на любом сообщении → «Закрепить в закладки».
                </div>
              ) : (
                <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                  {pinnedMessages.map((pm) => (
                    <div key={pm.id} style={{ padding: '6px 8px', borderRadius: 4, background: 'var(--bg-input)', border: '1px solid var(--border-soft)' }}>
                      <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 10.2, color: 'var(--accent)', marginBottom: 2 }}>
                        <span>{pm.author}</span>
                        <button type="button" style={{ background: 'none', border: 'none', color: 'var(--text-dim)', cursor: 'pointer' }} onClick={() => togglePin(pm.id)}>×</button>
                      </div>
                      <div style={{ fontSize: 11, color: 'var(--text-muted)' }}>{pm.text}</div>
                    </div>
                  ))}
                </div>
              )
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
                    <div>Статус: <strong style={{ color: daemonOnline ? 'var(--emerald)' : 'var(--text-dim)' }}>{daemonOnline ? 'Онлайн' : 'Остановлен'}</strong></div>
                    <div>Режим: <strong>{relayOnly ? 'Relay-only' : 'Direct / Relay'}</strong></div>
                    <div>Репозиторий: <span className="mono">{bootstrapRepo}</span></div>
                    <UiButton size="xs" onClick={() => void refreshDaemon().then(() => onToast('Статус asrx-p2p обновлён'))}>
                      Обновить статус
                    </UiButton>
                    {onOpenP2pSettings && (
                      <UiButton size="xs" onClick={onOpenP2pSettings}>
                        Настройки P2P
                      </UiButton>
                    )}
                    <div
                      style={{
                        marginTop: 6,
                        padding: 8,
                        borderRadius: 'var(--radius)',
                        border: '1px solid var(--border)',
                        background: 'var(--bg-surface)',
                        display: 'flex',
                        flexDirection: 'column',
                        gap: 5,
                      }}
                    >
                      <strong style={{ fontSize: 11.2, color: 'var(--text)' }}>Модули сообщества</strong>
                      {P2P_STACK_MODULES.map(([k, v]) => (
                        <div
                          key={k}
                          style={{
                            display: 'flex',
                            justifyContent: 'space-between',
                            gap: 6,
                            fontSize: 10.4,
                            borderBottom: '1px solid var(--border-soft)',
                            paddingBottom: 3,
                          }}
                        >
                          <span className="mono" style={{ color: 'var(--accent)', whiteSpace: 'nowrap' }}>{k}</span>
                          <span style={{ color: 'var(--text-dim)', textAlign: 'right', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{v}</span>
                        </div>
                      ))}
                    </div>
                  </div>
                )}
                {p2pTab === 'contacts' && (
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 6, color: 'var(--text-muted)', lineHeight: 1.45 }}>
                    <div>Пиров онлайн: <strong>{peersCount}</strong></div>
                    <UiButton
                      size="xs"
                      disabled={!daemonOnline}
                      onClick={async () => {
                        try {
                          await parityBridge.sendP2pDaemonCommand({ cmd: 'list_peer_prefs' });
                          onToast('Запрос списка контактов отправлен в asrx-p2p');
                        } catch (err) {
                          onToast(`Ошибка контактов: ${err instanceof Error ? err.message : String(err)}`);
                        }
                      }}
                    >
                      Обновить контакты
                    </UiButton>
                  </div>
                )}
                {p2pTab === 'diag' && (
                  <div className="mono" style={{ fontSize: 10.4, color: 'var(--text-dim)', lineHeight: 1.6 }}>
                    asrx-p2p: {daemonOnline ? 'online' : 'offline'}<br />
                    peers: {peersCount}<br />
                    node_id: {nodeIdFull ? `${nodeIdFull.slice(0, 12)}…` : '—'}<br />
                    chat.db: {daemon?.chat_db_bytes ? `${Math.round(daemon.chat_db_bytes / 1024)} КБ` : (dbCat ? dbCat.size_text : '—')}<br />
                    blobs: {daemon?.blobs_bytes ? `${Math.round(daemon.blobs_bytes / 1024)} КБ` : (cacheCat ? cacheCat.size_text : '—')}
                  </div>
                )}
              </>
            )}
        </aside>
      )}
    </div>
  );
};
