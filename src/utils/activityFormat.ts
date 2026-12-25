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
 * Formats a single Real-Time Monitor event with full local timestamp and optional details.
 */
export function formatActivityEventLine(e: ActivityEvent): string {
  const dt = new Date(e.timestamp_ms);
  const pad = (n: number, w = 2) => String(n).padStart(w, '0');
  const stamp = `${dt.getFullYear()}-${pad(dt.getMonth() + 1)}-${pad(dt.getDate())} ${pad(dt.getHours())}:${pad(dt.getMinutes())}:${pad(dt.getSeconds())}.${pad(dt.getMilliseconds(), 3)}`;
  const det = e.details ? ` | ${e.details.replace(/\s+/g, ' ').trim()}` : '';
  return `[${stamp}] [${e.status.toUpperCase()}] [${e.module}] [${e.source}] [${e.action_title}] ${e.message} (${e.duration_ms} ms) | ${e.trace_id}${det}`;
}

export function formatSessionLogText(events: ActivityEvent[]): { text: string; count: number } {
  const session = getCurrentSessionEvents(events);
  return {
    text: session.map(formatActivityEventLine).join('\n'),
    count: session.length,
  };
}
