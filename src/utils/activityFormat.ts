import type { ActivityEvent } from '../types/argus';

/**
 * Returns events from the latest app launch (starting at the last `=== Старт AsrX ===` marker).
 * If no boot marker is present in the buffer, returns all provided events.
 */
export function getCurrentSessionEvents(events: ActivityEvent[]): ActivityEvent[] {
  for (let i = events.length - 1; i >= 0; i -= 1) {
    const ev = events[i];
    if (
      (ev.action_title && ev.action_title.includes('=== Старт AsrX')) ||
      (ev.message && ev.message.includes('=== Старт AsrX'))
    ) {
      return events.slice(i);
    }
  }
  return events;
}

export function getSessionStartMs(events: ActivityEvent[]): number {
  const sess = getCurrentSessionEvents(events);
  return sess[0]?.timestamp_ms ?? 0;
}

/**
 * Returns true only if the current launch session has an active `running` task
 * that has not yet been superseded by a terminal status (`ok`/`warn`/`error`)
 * and is within a fresh 60s window (so stale/orphaned records cannot keep GPU animations running forever).
 */
export function hasActiveRunningTask(events: ActivityEvent[], nowMs = Date.now()): boolean {
  const session = getCurrentSessionEvents(events);
  if (session.length === 0) return false;
  const closedTraceIds = new Set<string>();
  const closedUpdateKeys = new Set<string>();
  for (let i = session.length - 1; i >= 0; i -= 1) {
    const ev = session[i];
    if (ev.status !== 'running') {
      if (ev.trace_id) closedTraceIds.add(ev.trace_id);
      if (ev.update_key) closedUpdateKeys.add(`${ev.update_key}:${ev.trace_id}`);
      continue;
    }
    if (ev.trace_id && closedTraceIds.has(ev.trace_id)) continue;
    if (ev.update_key && closedUpdateKeys.has(`${ev.update_key}:${ev.trace_id}`)) continue;
    if (nowMs - ev.timestamp_ms <= 60_000) {
      return true;
    }
  }
  return false;
}

/**
 * Formats a single Real-Time Monitor event in a compact AI-first format.
 * Collapses repeated IPC command names and includes MM-DD only when needed.
 */
export function formatActivityEventLine(
  e: ActivityEvent,
  seq?: number,
  includeDate = false
): string {
  const dt = new Date(e.timestamp_ms);
  const pad = (n: number, w = 2) => String(n).padStart(w, '0');
  const timePart = `${pad(dt.getHours())}:${pad(dt.getMinutes())}:${pad(dt.getSeconds())}.${pad(dt.getMilliseconds(), 3)}`;
  const stamp = includeDate ? `${pad(dt.getMonth() + 1)}-${pad(dt.getDate())} ${timePart}` : timePart;
  const seqPart = typeof seq === 'number' ? `#${seq} ` : '';
  const lvl = e.status.toUpperCase().padEnd(5, ' ');
  const isSlowIpc = e.action_title.startsWith('Медленный IPC: ');
  const eventTag = isSlowIpc ? 'SLOW' : e.action_title;
  const msgClean = isSlowIpc && e.message.includes('выполнялась ') ? '' : e.message.trim();
  const det = e.details ? ` | ${e.details.replace(/\s+/g, ' ').trim()}` : '';
  const durPart = e.duration_ms > 0 ? ` dur=${e.duration_ms}ms` : '';
  const tidPart = e.trace_id ? ` tid=${e.trace_id}` : '';
  const msgPart = msgClean ? ` ${msgClean}` : '';
  return `${seqPart}${stamp} ${lvl} ${e.module}::${e.source} [${eventTag}]${tidPart}${durPart}${msgPart}${det}`;
}

export function formatSessionPassportHeader(session: ActivityEvent[]): string {
  const errors = session.filter((e) => e.status === 'error').length;
  const warns = session.filter((e) => e.status === 'warn' || e.status === 'retry').length;
  const slowIpc = session.filter((e) => e.action_title.startsWith('Медленный IPC')).length;
  const longTasks = session.filter((e) => e.action_title.startsWith('Подвисание UI')).length;
  const mediaErrs = session.filter((e) => e.action_title.includes('<audio>') || e.action_title.includes('<video>')).length;

  const topSlow = session
    .filter((e) => e.duration_ms > 0)
    .slice()
    .sort((a, b) => b.duration_ms - a.duration_ms)
    .slice(0, 5)
    .map((e) => `${e.module}/${e.action_title}: ${e.duration_ms} ms`)
    .join(' | ');

  const bootEv = session.find((e) => e.action_title.includes('=== Старт AsrX'));
  const bootSummary = session.find((e) => e.action_title.includes('Сводка старта'));
  const startDay = (() => {
    const ts = bootEv?.timestamp_ms ?? session[0]?.timestamp_ms;
    if (!ts) return '';
    const d = new Date(ts);
    const pad = (n: number) => String(n).padStart(2, '0');
    return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
  })();
  const vp =
    typeof window !== 'undefined'
      ? `${window.innerWidth}x${window.innerHeight}@${(window.devicePixelRatio || 1).toFixed(1)}`
      : 'ssr';
  const online = typeof navigator !== 'undefined' ? (navigator.onLine ? 'online' : 'offline') : '?';
  const lines = [
    '=== ПАСПОРТ СЕССИИ AsrX ===',
    `Дата: ${startDay || '?'} | Старт: ${bootEv?.message ?? 'без маркера'} | Экран: ${vp} | Сеть браузера: ${online}`,
    `Событий: ${session.length} | ERRORS=${errors} | WARNS=${warns} | SlowIPC=${slowIpc} | LongTasks=${longTasks} | MediaErr=${mediaErrs}`,
  ];
  if (bootSummary) lines.push(`Boot Waterfall: ${bootSummary.message}`);
  if (topSlow) lines.push(`Топ-5 медленных: ${topSlow}`);
  lines.push('===========================');
  return lines.join('\n');
}

export function formatSessionLogText(events: ActivityEvent[], rustPassport?: string): { text: string; count: number } {
  const session = getCurrentSessionEvents(events);
  const firstDay = session[0] ? new Date(session[0].timestamp_ms).toDateString() : '';
  const spansDays = session.some((e) => new Date(e.timestamp_ms).toDateString() !== firstDay);
  const header = formatSessionPassportHeader(session);
  const body = session
    .map((e, idx) => formatActivityEventLine(e, idx + 1, spansDays))
    .join('\n');
  const fullHeader = rustPassport?.trim() ? `${header}\n${rustPassport.trim()}` : header;
  return {
    text: body ? `${fullHeader}\n${body}` : fullHeader,
    count: session.length,
  };
}

/**
 * Fetches the live Rust session passport (OS, CPU/RAM, SQLite WAL, 11/11 sidecars)
 * with a 450 ms safety timeout and prepends it to the current session log text.
 */
export async function buildFullSessionLogText(events: ActivityEvent[]): Promise<{ text: string; count: number }> {
  let rustPassport = '';
  try {
    const { isTauriRuntime, tauriBridge } = await import('../api/tauriBridge');
    if (isTauriRuntime()) {
      rustPassport = await Promise.race([
        tauriBridge.getSessionPassport(),
        new Promise<string>((resolve) => window.setTimeout(() => resolve(''), 450)),
      ]);
    }
  } catch {
    rustPassport = '';
  }
  return formatSessionLogText(events, rustPassport);
}

/**
 * Reliable cross-platform clipboard writer (fixes macOS WKWebView dropping user gesture after async IPC).
 * Tries native Rust `write_clipboard_text` first, then Web Clipboard API, then hidden textarea execCommand.
 */
export async function copyTextToClipboard(
  text: string
): Promise<{ ok: boolean; via: 'native' | 'web' | 'exec' | 'none'; error?: string }> {
  let lastErr = '';
  try {
    const { isTauriRuntime, tauriBridge } = await import('../api/tauriBridge');
    if (isTauriRuntime()) {
      await tauriBridge.writeClipboardText(text);
      return { ok: true, via: 'native' };
    }
  } catch (err) {
    lastErr = err instanceof Error ? err.message : String(err);
  }
  if (typeof navigator !== 'undefined' && navigator.clipboard?.writeText) {
    try {
      await navigator.clipboard.writeText(text);
      return { ok: true, via: 'web' };
    } catch (err) {
      lastErr = lastErr || (err instanceof Error ? err.message : String(err));
    }
  }
  if (typeof document !== 'undefined') {
    try {
      const ta = document.createElement('textarea');
      ta.value = text;
      ta.setAttribute('readonly', '');
      ta.style.position = 'fixed';
      ta.style.top = '-9999px';
      ta.style.opacity = '0';
      document.body.appendChild(ta);
      ta.focus();
      ta.select();
      const ok = document.execCommand('copy');
      document.body.removeChild(ta);
      if (ok) return { ok: true, via: 'exec' };
      lastErr = lastErr || 'execCommand(copy) returned false';
    } catch (err) {
      lastErr = lastErr || (err instanceof Error ? err.message : String(err));
    }
  }
  return { ok: false, via: 'none', error: lastErr || 'Буфер обмена недоступен' };
}
