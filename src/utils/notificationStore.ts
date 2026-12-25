import type { AppNotificationItem, NotificationLevel, NotificationPrefs } from '../types/argus';

const LS_ITEMS_KEY = 'asrx_notifications_log_v1';
const LS_PREFS_KEY = 'asrx_notifications_prefs_v1';
const MAX_NOTIFICATIONS = 250;

export const DEFAULT_NOTIFICATION_PREFS: NotificationPrefs = {
  show_popups: true,
  popup_duration_sec: 4,
  important_only: true,
  vpn_alerts: true,
  max_visible_popups: 5,
};

const listeners = new Set<() => void>();
function emitChange(): void {
  listeners.forEach((fn) => fn());
}

export function loadNotificationPrefs(): NotificationPrefs {
  try {
    const raw = window.localStorage.getItem(LS_PREFS_KEY);
    if (!raw) return DEFAULT_NOTIFICATION_PREFS;
    const parsed = JSON.parse(raw) as Partial<NotificationPrefs>;
    return {
      ...DEFAULT_NOTIFICATION_PREFS,
      ...parsed,
      popup_duration_sec: Math.max(2, Math.min(15, Number(parsed.popup_duration_sec ?? 4))),
      max_visible_popups: Math.max(1, Math.min(8, Number(parsed.max_visible_popups ?? 5))),
    };
  } catch {
    return DEFAULT_NOTIFICATION_PREFS;
  }
}

export function saveNotificationPrefs(prefs: NotificationPrefs): NotificationPrefs {
  const next: NotificationPrefs = {
    ...DEFAULT_NOTIFICATION_PREFS,
    ...prefs,
    popup_duration_sec: Math.max(2, Math.min(15, Math.round(prefs.popup_duration_sec || 4))),
    max_visible_popups: Math.max(1, Math.min(8, Math.round(prefs.max_visible_popups || 5))),
  };
  try {
    window.localStorage.setItem(LS_PREFS_KEY, JSON.stringify(next));
  } catch {
    // ignore storage quota
  }
  emitChange();
  return next;
}

export function loadNotifications(): AppNotificationItem[] {
  try {
    const raw = window.localStorage.getItem(LS_ITEMS_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

function saveNotifications(items: AppNotificationItem[]): void {
  try {
    window.localStorage.setItem(LS_ITEMS_KEY, JSON.stringify(items.slice(0, MAX_NOTIFICATIONS)));
  } catch {
    // ignore storage quota
  }
  emitChange();
}

export function inferNotificationLevel(msg: string, explicit?: NotificationLevel): NotificationLevel {
  if (explicit) return explicit;
  const low = msg.toLowerCase();
  if (low.includes('ошибк') || low.includes('не удалось') || low.includes('error') || low.includes('сбой')) {
    return 'error';
  }
  if (
    low.includes('переключ') ||
    low.includes('недоступ') ||
    low.includes('обычный интернет') ||
    low.includes('win прокси откл') ||
    low.includes('warn') ||
    low.includes('отпал')
  ) {
    return 'warn';
  }
  if (low.includes('скриншот') || low.includes('сохран') || low.includes('запущен') || low.includes('включ')) {
    return 'ok';
  }
  return 'info';
}

export function appendNotificationItem(item: {
  id?: string;
  module?: string;
  level?: NotificationLevel;
  title?: string;
  message: string;
  timestamp_ms?: number;
  important?: boolean;
}): AppNotificationItem {
  const prefs = loadNotificationPrefs();
  const level = inferNotificationLevel(item.message, item.level);
  const mod = (item.module || 'Система').trim();
  const entry: AppNotificationItem = {
    id: item.id || `ntf-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
    module: mod,
    level,
    title: (item.title || mod).trim(),
    message: item.message.trim(),
    timestamp_ms: item.timestamp_ms || Date.now(),
    read: false,
  };
  const isImportant =
    item.important !== false &&
    (!prefs.important_only ||
      level === 'warn' ||
      level === 'error' ||
      mod === 'VPN' ||
      mod === 'Tor' ||
      mod === 'Скриншот' ||
      mod === 'Обновление' ||
      mod === 'Загрузки' ||
      mod === 'Бэкап');
  if (!isImportant) {
    return entry;
  }
  const cur = loadNotifications();
  if (cur.some((x) => x.id === entry.id)) {
    return entry;
  }
  // Avoid rapid identical spam within 2s.
  if (
    cur[0] &&
    cur[0].message === entry.message &&
    cur[0].module === entry.module &&
    Math.abs(entry.timestamp_ms - cur[0].timestamp_ms) < 2000
  ) {
    return cur[0];
  }
  saveNotifications([entry, ...cur]);
  return entry;
}

export function markAllNotificationsRead(): void {
  const cur = loadNotifications();
  if (cur.every((x) => x.read)) return;
  saveNotifications(cur.map((x) => ({ ...x, read: true })));
}

export function clearNotifications(): void {
  saveNotifications([]);
}

export function subscribeNotifications(fn: () => void): () => void {
  listeners.add(fn);
  return () => {
    listeners.delete(fn);
  };
}
