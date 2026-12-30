/**
 * Unified client-side activity logger & global UI/error/media capture.
 * Forwards semantic button clicks, action traces, playback errors, and JS exceptions
 * into the 10,000-event persistent monitor (`activity-ring.jsonl` + `torrserver-ui.log`).
 */
import { isTauriRuntime, tauriBridge } from '../api/tauriBridge';
import type { ActivityStatus } from '../types/argus';
import { formatUiSnapshotSuffix, initUiBootWaterfall, recordClickTrace, recordUiBootPhase } from './uiTraceContext';

export interface LogActionOptions {
  source?: string;
  durationMs?: number;
  traceId?: string;
  details?: string;
  updateKey?: string;
}

const SECRET_URI_RE = /\b(vpn|vless|vmess|trojan|hy2|hysteria2|ss):\/\/[^\s"'<>)]{12,}/gi;
const URL_BASIC_AUTH_RE = /:\/\/([^/\s:@]+):([^/\s@]+)@/gi;
const SECRET_KV_RE =
  /\b(private[_-]?key|preshared[_-]?key|passphrase|password|passwd|pass|pwd|secret|x-api-key|api[_-]?key|proxy-authorization|authorization|set-cookie|cookie|access_token|refresh_token|session[_-]?id|js[_-]?token|ndus|token)\s*"?\s*([:=])\s*(?:"([^"]*)"|(bearer\s+[^\s&,;"']+)|([^\s&,;"']+))/gi;

let nextShortTid = 1;
export function allocShortTraceId(prefix = 't'): string {
  const id = `${prefix}${nextShortTid}`;
  nextShortTid += 1;
  return id;
}

export function sanitizeClientLogText(raw: string): string {
  if (!raw) return '';
  let out = raw.replace(SECRET_URI_RE, '$1://[redacted]');
  out = out.replace(URL_BASIC_AUTH_RE, '://[redacted]@');
  out = out.replace(SECRET_KV_RE, (_m, k: string, sep: string, qv?: string, bv?: string) => {
    if (qv !== undefined) return `${k}"${sep}"[redacted]"`;
    if (bv !== undefined) return `${k}${sep}Bearer [redacted]`;
    return `${k}${sep}[redacted]`;
  });
  return out.length > 2400 ? `${out.slice(0, 2400)}…[truncated]` : out;
}

export function recordPerfSpan(
  module: string,
  actionTitle: string,
  durationMs: number,
  details?: string,
  warnThresholdMs = 500
): void {
  const ms = Math.max(0, Math.round(durationMs));
  logUiAction(module, ms >= warnThresholdMs ? 'warn' : 'ok', actionTitle, `${ms} ms`, {
    source: 'Perf',
    durationMs: ms,
    details,
  });
}

export function logUiAction(
  module: string,
  status: ActivityStatus,
  actionTitle: string,
  message: string,
  opts?: LogActionOptions
): void {
  const cleanTitle = sanitizeClientLogText(actionTitle);
  const cleanMsg = sanitizeClientLogText(message);
  const cleanDetails = opts?.details ? sanitizeClientLogText(opts.details) : undefined;
  tauriBridge.recordUiActivity({
    module,
    status,
    action_title: cleanTitle,
    message: cleanMsg,
    source: opts?.source || 'UI',
    duration_ms: opts?.durationMs ?? 0,
    trace_id: opts?.traceId,
    details: cleanDetails,
    update_key: opts?.updateKey,
  });
}

export async function traceAsyncAction<T>(
  module: string,
  actionTitle: string,
  fn: (traceId: string) => Promise<T>,
  opts?: { source?: string; startMessage?: string; okMessage?: (val: T) => string }
): Promise<T> {
  const traceId = allocShortTraceId('t');
  const t0 = performance.now();
  logUiAction(module, 'running', actionTitle, opts?.startMessage || actionTitle, {
    source: opts?.source || 'UI',
    traceId,
    updateKey: traceId,
  });
  try {
    const val = await fn(traceId);
    const dur = Math.max(0, Math.round(performance.now() - t0));
    logUiAction(module, 'ok', actionTitle, opts?.okMessage ? opts.okMessage(val) : 'Готово', {
      source: opts?.source || 'UI',
      durationMs: dur,
      traceId,
      updateKey: traceId,
    });
    return val;
  } catch (err) {
    const dur = Math.max(0, Math.round(performance.now() - t0));
    const msg = err instanceof Error ? err.message : String(err);
    logUiAction(module, 'error', actionTitle, msg, {
      source: opts?.source || 'UI',
      durationMs: dur,
      traceId,
      updateKey: traceId,
    });
    throw err;
  }
}

function inferClickLabel(el: HTMLElement): { label: string; module: string } | null {
  const explicit = el.getAttribute('data-log-action');
  if (explicit) {
    return {
      label: explicit.trim().slice(0, 100),
      module: el.getAttribute('data-log-module') || 'UI',
    };
  }
  const aria = el.getAttribute('aria-label') || el.getAttribute('title') || '';
  const text = (el.textContent || '').replace(/\s+/g, ' ').trim();
  const label = (aria || text).slice(0, 90);
  if (!label || label.length < 2) return null;

  let module = 'UI';
  if (el.closest('.left-sidebar')) module = 'Навигация';
  else if (el.closest('.settings-view')) module = 'Настройки';
  else if (el.closest('.audio-bar') || el.closest('.hum-deck')) module = 'Аудио';
  else if (el.closest('.z3-header')) module = 'Шапка';
  else if (el.closest('.z5-wrap')) module = 'Таблица';
  return { label, module };
}

let captureInstalled = false;

export function installGlobalActivityCapture(): () => void {
  if (typeof window === 'undefined' || captureInstalled) {
    return () => undefined;
  }
  captureInstalled = true;

  let lastClickKey = '';
  let lastClickTs = 0;

  const onClick = (ev: MouseEvent) => {
    const target = ev.target as HTMLElement | null;
    if (!target) return;
    const interactive = target.closest(
      'button, [role="button"], a[href], summary, [data-log-action]'
    ) as HTMLElement | null;
    if (!interactive) return;
    if (interactive.matches(':disabled') || interactive.getAttribute('aria-disabled') === 'true') return;
    // Skip clicks inside password/secret inputs or trace popover clear/close loops if needed
    if (interactive.closest('[data-log-ignore="true"]')) return;

    const info = inferClickLabel(interactive);
    if (!info) return;
    const now = Date.now();
    const dedupKey = `${info.module}:${info.label}`;
    if (dedupKey === lastClickKey && now - lastClickTs < 450) return;
    lastClickKey = dedupKey;
    lastClickTs = now;

    const clickTraceId = allocShortTraceId('t');
    recordClickTrace(clickTraceId, info.label);

    logUiAction(info.module, 'ok', 'Клик UI', `Нажато: «${info.label}»`, {
      source: isTauriRuntime() ? 'UI Click' : 'Preview Click',
      traceId: clickTraceId,
    });
  };

  const onWindowError = (ev: ErrorEvent) => {
    const msg = ev.message || 'Необработанная ошибка JS';
    const loc = ev.filename ? `${ev.filename.split('/').pop()}:${ev.lineno}:${ev.colno}` : 'window';
    const ctx = formatUiSnapshotSuffix();
    const stack = ev.error?.stack ? String(ev.error.stack).slice(0, 1400) : '';
    logUiAction('UI', 'error', 'Ошибка JS', msg, {
      source: loc,
      details: [ctx, stack].filter(Boolean).join(' | ') || undefined,
    });
  };

  const onUnhandledRejection = (ev: PromiseRejectionEvent) => {
    const reason = ev.reason;
    const msg = reason instanceof Error ? reason.message : String(reason ?? 'Unhandled promise rejection');
    const ctx = formatUiSnapshotSuffix();
    const stack = reason instanceof Error && reason.stack ? reason.stack.slice(0, 1400) : '';
    logUiAction('UI', 'error', 'Unhandled Rejection', msg, {
      source: 'Promise',
      details: [ctx, stack].filter(Boolean).join(' | ') || undefined,
    });
  };

  const onMediaError = (ev: Event) => {
    const target = ev.target as HTMLMediaElement | null;
    if (!target || (target.tagName !== 'AUDIO' && target.tagName !== 'VIDEO')) return;
    const code = target.error?.code ?? 0;
    const src = (target.currentSrc || target.src || '').slice(0, 140);
    const codeText =
      code === 1
        ? 'ABORTED'
        : code === 2
          ? 'NETWORK'
          : code === 3
            ? 'DECODE'
            : code === 4
              ? 'SRC_NOT_SUPPORTED'
              : `CODE_${code}`;
    logUiAction('Аудио', 'error', `Ошибка <${target.tagName.toLowerCase()}>`, `${codeText}: ${src || 'без URL'}`, {
      source: target.tagName,
      details: formatUiSnapshotSuffix() || undefined,
    });
  };

  // Detect UI stalls (> 180 ms) via Long Task observer + lightweight rAF watchdog (rate-limited).
  let lastFreezeTs = 0;
  const reportFreeze = (durMs: number, source: string) => {
    const now = Date.now();
    if (document.hidden || durMs < 180 || now - lastFreezeTs < 2000) return;
    lastFreezeTs = now;
    logUiAction('UI', durMs >= 500 ? 'error' : 'warn', 'Подвисание UI', `Главный поток занят ${Math.round(durMs)} ms`, {
      source,
      durationMs: Math.round(durMs),
      details: formatUiSnapshotSuffix() || undefined,
    });
  };

  let perfObs: PerformanceObserver | null = null;
  try {
    if (typeof PerformanceObserver !== 'undefined') {
      perfObs = new PerformanceObserver((list) => {
        for (const entry of list.getEntries()) {
          if (entry.duration >= 180) {
            reportFreeze(entry.duration, 'LongTask');
          }
        }
      });
      perfObs.observe({ entryTypes: ['longtask'] });
    }
  } catch {
    perfObs = null;
  }

  let fallbackTimer = 0;
  let lastTickTs = performance.now();
  if (!perfObs) {
    fallbackTimer = window.setInterval(() => {
      const now = performance.now();
      const delta = now - lastTickTs;
      lastTickTs = now;
      if (!document.hidden && delta >= 1220) {
        reportFreeze(delta - 1000, 'Timer');
      }
    }, 1000);
  }

  // Report frontend boot hydration timing captured in src/main.tsx once and start UI Boot Waterfall.
  initUiBootWaterfall((summary, totalMs) => {
    logUiAction('Система', totalMs > 10000 ? 'warn' : 'ok', 'Сводка старта (UI Waterfall)', `UI загрузился за ${totalMs} ms: ${summary}`, {
      source: 'BootUI',
      durationMs: totalMs,
    });
  });
  const bootStats = (window as unknown as { __asrxBootStats?: { hydrateMs: number; mountMs: number } }).__asrxBootStats;
  if (bootStats) {
    (window as unknown as { __asrxBootStats?: unknown }).__asrxBootStats = undefined;
    recordUiBootPhase('hydrate', bootStats.hydrateMs);
    recordPerfSpan('Система', 'Гидратация UI (ui_state.json)', bootStats.hydrateMs, `viewport=${window.innerWidth}x${window.innerHeight}`);
  }

  document.addEventListener('click', onClick, true);
  window.addEventListener('error', onWindowError);
  window.addEventListener('unhandledrejection', onUnhandledRejection);
  document.addEventListener('error', onMediaError, true);

  return () => {
    captureInstalled = false;
    try { perfObs?.disconnect(); } catch { /* ignore */ }
    if (fallbackTimer) window.clearInterval(fallbackTimer);
    document.removeEventListener('click', onClick, true);
    window.removeEventListener('error', onWindowError);
    window.removeEventListener('unhandledrejection', onUnhandledRejection);
    document.removeEventListener('error', onMediaError, true);
  };
}
