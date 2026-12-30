import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { tauriBridge } from '../../api/tauriBridge';
import type { ActivityEvent } from '../../types/argus';
import type { DiagnosticsSnapshot, ProcessMetricItem, SelfCheckItem } from '../../types/stage3';
import { buildFullSessionLogText, copyTextToClipboard, formatActivityEventLine, getCurrentSessionEvents } from '../../utils/activityFormat';
import { getDeepLogEnabled, setDeepLogEnabled } from '../../utils/uiTraceContext';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton } from '../primitives/UiControl';

interface HistoryPoint {
  ts: number;
  totalCpu: number;
  totalRam: number;
  uiCpu: number;
  uiRam: number;
  mtxRam: number;
  rqRam: number;
}

const DIAG_HISTORY_KEY = 'asrx_diag_history_v1';
const MAX_HISTORY_POINTS = 40;

function loadDiagHistory(): HistoryPoint[] {
  try {
    const raw = window.localStorage.getItem(DIAG_HISTORY_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed.slice(-MAX_HISTORY_POINTS) : [];
  } catch {
    return [];
  }
}

function saveDiagHistory(points: HistoryPoint[]): void {
  try {
    window.localStorage.setItem(DIAG_HISTORY_KEY, JSON.stringify(points.slice(-MAX_HISTORY_POINTS)));
  } catch {
    // ignore storage quota errors
  }
}

interface DiagnosticsPanelProps {
  events: ActivityEvent[];
  highlightTraceId?: string;
  onClearHighlightTraceId?: () => void;
  sessionShotCount?: number;
  onCopySessionScreenshot?: () => void;
  onCaptureScreenshot?: () => void;
  onToast: (msg: string) => void;
}

function fmtBps(bps: number): string {
  if (bps >= 1_000_000) return `${(bps / 1_000_000).toFixed(1)} МБ/с`;
  if (bps >= 1_000) return `${Math.round(bps / 1_000)} КБ/с`;
  return `${Math.max(0, Math.round(bps))} Б/с`;
}

export const DiagnosticsPanel: React.FC<DiagnosticsPanelProps> = ({
  events,
  highlightTraceId,
  onClearHighlightTraceId,
  sessionShotCount = 0,
  onCopySessionScreenshot,
  onCaptureScreenshot,
  onToast,
}) => {
  const [filter, setFilter] = useState<'all' | 'running' | 'retry' | 'warn' | 'error' | 'ok' | 'slow'>('all');
  const [deepLog, setDeepLog] = useState<boolean>(() => getDeepLogEnabled());
  const [search, setSearch] = useState('');
  const [grouped, setGrouped] = useState(true);
  const [paused, setPaused] = useState(false);
  const [pausedSnapshot, setPausedSnapshot] = useState<ActivityEvent[] | null>(null);
  const [autoscroll, setAutoscroll] = useState(true);
  const [logLevel, setLogLevel] = useState<'ALL' | 'INFO' | 'WARN' | 'ERROR'>('ALL');
  const [logSource, setLogSource] = useState<'app' | 'vpn' | 'vpn_check' | 'tor' | 'crash'>('app');
  const [sourceLines, setSourceLines] = useState<string[]>([]);
  const [showLogViewer, setShowLogViewer] = useState(false);
  const [visibleLimit, setVisibleLimit] = useState(500);
  const [scope, setScope] = useState<'session' | 'all'>('session');

  const [snapshot, setSnapshot] = useState<DiagnosticsSnapshot | null>(null);
  const [history, setHistory] = useState<HistoryPoint[]>(() => loadDiagHistory());
  const [procSort, setProcSort] = useState<'ram' | 'cpu' | 'pid'>('ram');
  const [selfChecks, setSelfChecks] = useState<SelfCheckItem[]>([]);
  const [checking, setChecking] = useState(false);
  const [fixing, setFixing] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [exportingBundle, setExportingBundle] = useState(false);
  const [shotPreview, setShotPreview] = useState<{ url: string; title: string; path: string } | null>(null);

  const tableWrapRef = useRef<HTMLDivElement | null>(null);
  const lastHistorySaveRef = useRef<number>(0);

  const refreshSnapshot = useCallback(async () => {
    try {
      const snap = await tauriBridge.getDiagnosticsSnapshot();
      setSnapshot(snap);
      const totalRam =
        typeof snap.total_private_ram_mb === 'number' && snap.total_private_ram_mb > 0
          ? snap.total_private_ram_mb
          : typeof snap.total_ram_mb === 'number' && snap.total_ram_mb > 0
            ? snap.total_ram_mb
            : snap.ui_ram_mb + snap.matrix_ram_mb + snap.rqbit_ram_mb;
      const totalCpu =
        typeof snap.total_cpu_pct === 'number' ? snap.total_cpu_pct : snap.ui_cpu_pct;
      setHistory((prev) => {
        const now = Date.now();
        const next: HistoryPoint[] = [
          ...prev,
          {
            ts: now,
            totalCpu,
            totalRam,
            uiCpu: snap.ui_cpu_pct,
            uiRam: snap.ui_ram_mb,
            mtxRam: snap.matrix_ram_mb,
            rqRam: snap.rqbit_ram_mb,
          },
        ].slice(-MAX_HISTORY_POINTS);
        if (now - lastHistorySaveRef.current >= 12_000) {
          lastHistorySaveRef.current = now;
          saveDiagHistory(next);
        }
        return next;
      });
    } catch {
      // Ignore transient poll errors
    }
  }, []);

  const runSelfCheck = useCallback(
    async (notify = false) => {
      setChecking(true);
      try {
        const res = await tauriBridge.runSystemSelfCheck();
        setSelfChecks(res);
        if (notify) {
          const okN = res.filter((r) => r.status === 'OK').length;
          const warnN = res.filter((r) => r.status === 'WARN').length;
          const errN = res.filter((r) => r.status === 'ERROR').length;
          onToast(`Автопроверка: ${okN} OK, ${warnN} преды, ${errN} ошибок`);
        }
      } catch (err) {
        if (notify) onToast(`Ошибка проверки: ${err instanceof Error ? err.message : String(err)}`);
      } finally {
        setChecking(false);
      }
    },
    [onToast]
  );

  useEffect(() => {
    void refreshSnapshot();
    void runSelfCheck(false);
    const id = window.setInterval(() => {
      if (!paused && !document.hidden) {
        void refreshSnapshot();
      }
    }, 4000);
    return () => window.clearInterval(id);
  }, [paused, refreshSnapshot, runSelfCheck]);

  const activeEvents = paused && pausedSnapshot ? pausedSnapshot : events;

  const sessionEvents = useMemo(() => getCurrentSessionEvents(activeEvents), [activeEvents]);

  const scopedEvents = useMemo(() => {
    return scope === 'session' ? sessionEvents : activeEvents;
  }, [activeEvents, scope, sessionEvents]);

  const errorCount = scopedEvents.filter((e) => e.status === 'error').length;
  const warnCount = scopedEvents.filter((e) => e.status === 'warn' || e.status === 'retry').length;
  const runningCount = scopedEvents.filter((e) => e.status === 'running').length;

  const filteredEvents = useMemo(() => {
    return scopedEvents.filter((e) => {
      if (highlightTraceId && e.trace_id !== highlightTraceId) return false;
      if (filter === 'running' && e.status !== 'running') return false;
      if (filter === 'retry' && e.status !== 'retry') return false;
      if (filter === 'warn' && e.status !== 'warn' && e.status !== 'retry') return false;
      if (filter === 'error' && e.status !== 'error') return false;
      if (filter === 'ok' && e.status !== 'ok') return false;
      if (
        filter === 'slow' &&
        e.duration_ms < 300 &&
        !e.action_title.includes('Подвисание') &&
        !e.action_title.includes('Медленный')
      ) {
        return false;
      }
      if (search.trim()) {
        const q = search.toLowerCase();
        return (
          e.message.toLowerCase().includes(q) ||
          e.module.toLowerCase().includes(q) ||
          e.source.toLowerCase().includes(q) ||
          e.action_title.toLowerCase().includes(q) ||
          e.trace_id.toLowerCase().includes(q)
        );
      }
      return true;
    });
  }, [scopedEvents, highlightTraceId, filter, search]);

  const displayEvents = useMemo(() => {
    const list = filteredEvents.slice().reverse();
    if (!grouped) return list;
    // Group by trace_id preserving recency of each trace's latest event
    const seen = new Map<string, ActivityEvent[]>();
    for (const ev of list) {
      const bucket = seen.get(ev.trace_id);
      if (bucket) bucket.push(ev);
      else seen.set(ev.trace_id, [ev]);
    }
    const merged: ActivityEvent[] = [];
    for (const bucket of seen.values()) {
      merged.push(...bucket);
    }
    return merged;
  }, [filteredEvents, grouped]);

  useEffect(() => {
    if (autoscroll && !paused && tableWrapRef.current) {
      tableWrapRef.current.scrollTop = 0;
    }
  }, [autoscroll, paused, displayEvents.length]);

  const loadSourceLog = useCallback(async (src: 'app' | 'vpn' | 'vpn_check' | 'tor' | 'crash') => {
    const lines = await tauriBridge.readLogSourceTail(src, 300);
    setSourceLines(lines);
  }, []);

  useEffect(() => {
    if (showLogViewer && logSource !== 'app') {
      void loadSourceLog(logSource);
    }
  }, [showLogViewer, logSource, loadSourceLog]);

  const logLines = useMemo(() => {
    const raw = logSource === 'app' ? (snapshot?.app_log_lines ?? []) : sourceLines;
    if (raw.length === 0) {
      return [`Журнал (${logSource}) пока пуст или ещё не записан на диск.`];
    }
    if (logLevel === 'ALL') return raw;
    return raw.filter((l) => l.toUpperCase().includes(logLevel));
  }, [snapshot, sourceLines, logSource, logLevel]);

  const copyText = (text: string, msg: string) => {
    void copyTextToClipboard(text).then((res) => {
      if (res.ok) onToast(msg);
      else onToast(`Не удалось скопировать: ${res.error ?? 'ошибка буфера'}`);
    });
  };

  const formatEventLine = formatActivityEventLine;

  const handleOneClickFix = async () => {
    setFixing(true);
    try {
      const msg = await tauriBridge.runDiagnosticsOneClickFix();
      await Promise.all([refreshSnapshot(), runSelfCheck(false)]);
      onToast(msg);
    } catch (err) {
      onToast(`Автопочинка: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setFixing(false);
    }
  };

  const handleExportFile = async (format: 'md' | 'json') => {
    setExporting(true);
    try {
      const path = await tauriBridge.exportDiagnosticsReport(format, activeEvents.length);
      onToast(`Экспортировано: ${path}`);
    } catch (err) {
      onToast(`Ошибка экспорта: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setExporting(false);
    }
  };

  const handleExportUnifiedBundle = async () => {
    setExportingBundle(true);
    try {
      const res = await tauriBridge.exportUnifiedLogBundle();
      const kb = Math.max(1, Math.round(res.size_bytes / 1024));
      onToast(`Единый лог сохранён (${res.events_count} соб., ${kb} КБ): ${res.path}`);
    } catch (err) {
      onToast(`Ошибка экспорта единого лога: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setExportingBundle(false);
    }
  };

  const handleClearCrash = async () => {
    try {
      await tauriBridge.clearCrashLog();
      await refreshSnapshot();
      onToast('Логи падений (crash.log) очищены');
    } catch (err) {
      onToast(`Ошибка очистки: ${err instanceof Error ? err.message : String(err)}`);
    }
  };

  const handleTogglePause = () => {
    if (!paused) {
      setPausedSnapshot([...events]);
      setPaused(true);
    } else {
      setPausedSnapshot(null);
      setPaused(false);
    }
  };

  const totalWsRamMb =
    snapshot && typeof snapshot.total_ram_mb === 'number' && snapshot.total_ram_mb > 0
      ? snapshot.total_ram_mb
      : snapshot
        ? snapshot.ui_ram_mb + snapshot.matrix_ram_mb + snapshot.rqbit_ram_mb
        : 0;
  const hasPrivateRam =
    typeof snapshot?.total_private_ram_mb === 'number' && snapshot.total_private_ram_mb > 0;
  const totalRamMb = hasPrivateRam ? (snapshot!.total_private_ram_mb as number) : totalWsRamMb;
  const totalCpuPct =
    snapshot && typeof snapshot.total_cpu_pct === 'number'
      ? snapshot.total_cpu_pct
      : snapshot
        ? snapshot.ui_cpu_pct
        : 0;
  const peakCpu = history.reduce((m, p) => Math.max(m, p.totalCpu), totalCpuPct);
  const peakRam = history.reduce((m, p) => Math.max(m, p.totalRam), totalRamMb);

  const sortedProcesses = useMemo<ProcessMetricItem[]>(() => {
    const list = [...(snapshot?.processes ?? [])];
    list.sort((a, b) => {
      const aMem = typeof a.private_mb === 'number' ? a.private_mb : a.ram_mb;
      const bMem = typeof b.private_mb === 'number' ? b.private_mb : b.ram_mb;
      if (procSort === 'cpu') return b.cpu_pct - a.cpu_pct || bMem - aMem;
      if (procSort === 'pid') return a.pid - b.pid;
      return bMem - aMem || b.cpu_pct - a.cpu_pct;
    });
    return list;
  }, [snapshot?.processes, procSort]);

  const maxProcRam = Math.max(
    1,
    ...sortedProcesses.map((p) => (typeof p.private_mb === 'number' ? p.private_mb : p.ram_mb))
  );

  return (
    <>
      <section className="set-group">
        <div className="set-group-head">
          <span>Диагностика и Live-профайлер</span>
          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
            <UiButton size="xs" variant="primary" disabled={fixing} onClick={() => void handleOneClickFix()}>
              {fixing ? 'Исправление…' : 'Починить в 1 клик'}
            </UiButton>
            <UiButton
              size="xs"
              onClick={() =>
                copyText(
                  JSON.stringify(
                    {
                      snapshot,
                      history_peaks: { peak_cpu_pct: peakCpu, peak_ram_mb: peakRam, samples: history.length },
                      selfChecks,
                      errors: errorCount,
                      warns: warnCount,
                      recent_events: activeEvents.slice(-25),
                    },
                    null,
                    2
                  ),
                  'Реальный снимок диагностики скопирован для ИИ'
                )
              }
            >
              Скопировать снимок для ИИ
            </UiButton>
            <UiButton size="xs" variant="accent" disabled={exportingBundle} onClick={() => void handleExportUnifiedBundle()}>
              {exportingBundle ? 'Сборка…' : 'Единый лог (.txt)'}
            </UiButton>
            <UiButton size="xs" disabled={exporting} onClick={() => void handleExportFile('md')}>
              Экспорт Markdown
            </UiButton>
          </div>
        </div>

        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(150px, 1fr))', gap: 8, padding: 12 }}>
          {[
            {
              label: 'CPU (группа AsrX)',
              val: snapshot ? `${totalCpuPct.toFixed(1)}%` : '—',
              sub: snapshot ? `UI: ${snapshot.ui_cpu_pct.toFixed(1)}% · пик: ${peakCpu.toFixed(1)}%` : 'Процессы дерева',
            },
            {
              label: hasPrivateRam ? 'RAM Private (реал.)' : 'RAM (группа AsrX)',
              val: snapshot ? `${totalRamMb.toFixed(1)} MB` : '—',
              sub: snapshot
                ? hasPrivateRam
                  ? `WS сумма: ${totalWsRamMb.toFixed(0)} MB (с общ. DLL) · пик: ${peakRam.toFixed(0)} MB`
                  : `Пик: ${peakRam.toFixed(0)} MB · UI: ${snapshot.ui_ram_mb.toFixed(0)} MB`
                : 'Ожидание метрик…',
            },
            {
              label: 'MatriX / rqbit RAM',
              val: snapshot ? `${(snapshot.matrix_ram_mb + snapshot.rqbit_ram_mb).toFixed(0)} MB` : '—',
              sub: snapshot
                ? `MatriX: ${snapshot.matrix_ram_mb.toFixed(0)} MB · rqbit: ${snapshot.rqbit_ram_mb.toFixed(0)} MB`
                : 'Сайдкары',
            },
            {
              label: 'Кэш / Диск / ОС RAM',
              val: snapshot ? `${snapshot.matrix_cache_mb.toFixed(0)} MB` : '—',
              sub: snapshot
                ? `Диск: ${snapshot.free_disk_gb.toFixed(1)} ГБ · ОС: ${snapshot.system_ram_used_gb?.toFixed(1) ?? '—'}/${snapshot.system_ram_total_gb?.toFixed(1) ?? '—'} ГБ`
                : 'Кэш MatriX',
            },
            {
              label: 'Сеть / MatriX ping',
              val: snapshot ? fmtBps(snapshot.dl_bps) : '0 Б/с',
              sub: snapshot
                ? `↓ ${fmtBps(snapshot.dl_bps)} · ↑ ${fmtBps(snapshot.ul_bps)} · ${snapshot.matrix_online ? `пинг ${snapshot.matrix_ping_ms} мс` : 'Выкл'}`
                : '↓ 0 Б/с ↑ 0 Б/с',
            },
          ].map((kpi) => (
            <div
              key={kpi.label}
              style={{
                padding: '10px 12px',
                border: '1px solid var(--border)',
                borderRadius: 'var(--radius)',
                background: 'var(--bg-input)',
              }}
            >
              <div style={{ fontSize: 10.6, color: 'var(--text-dim)', marginBottom: 4 }}>{kpi.label}</div>
              <div className="mono tnum" style={{ fontSize: 18, fontWeight: 600 }}>{kpi.val}</div>
              <div style={{ fontSize: 10.4, color: 'var(--text-muted)', marginTop: 2 }}>{kpi.sub}</div>
            </div>
          ))}
        </div>
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span>Live-профайлер системы (обновление 4 с · 0% в фоне)</span>
          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
            <UiButton
              size="xs"
              onClick={() => {
                void refreshSnapshot();
                onToast('Метрики профайлера обновлены');
              }}
            >
              Обновить
            </UiButton>
            <UiButton
              size="xs"
              onClick={() => {
                setHistory([]);
                saveDiagHistory([]);
                onToast('История пиков CPU/RAM сброшена');
              }}
            >
              Сбросить пики
            </UiButton>
            <UiButton size="xs" onClick={() => void tauriBridge.openExternalUrl('http://127.0.0.1:8090')}>
              Веб-панель MatriX
            </UiButton>
            <UiButton size="xs" disabled={exporting} onClick={() => void handleExportFile('json')}>
              Экспорт JSON
            </UiButton>
          </div>
        </div>
        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(135px, 1fr))', gap: 8, padding: 12 }}>
          {[
            ['CPU группа', snapshot ? `${totalCpuPct.toFixed(1)}%` : '—'],
            [hasPrivateRam ? 'RAM Private / WS' : 'RAM группа', snapshot ? (hasPrivateRam ? `${totalRamMb.toFixed(0)} / ${totalWsRamMb.toFixed(0)} MB` : `${totalRamMb.toFixed(1)} MB`) : '—'],
            ['UI RAM / CPU', snapshot ? `${snapshot.ui_ram_mb.toFixed(0)} MB · ${snapshot.ui_cpu_pct.toFixed(1)}%` : '—'],
            ['MatriX RAM', snapshot ? `${snapshot.matrix_ram_mb.toFixed(1)} MB` : '—'],
            ['rqbit RAM', snapshot ? `${snapshot.rqbit_ram_mb.toFixed(1)} MB` : '—'],
            ['Кэш MatriX', snapshot ? `${snapshot.matrix_cache_mb.toFixed(1)} MB` : '—'],
            ['Процессов', snapshot ? `${sortedProcesses.length} шт. (${snapshot.running_sidecars_count} сайдк.)` : '—'],
            ['Ошибки / Предупр.', `${errorCount} / ${warnCount}`],
          ].map(([lbl, val]) => (
            <div key={lbl} style={{ padding: '7px 10px', border: '1px solid var(--border-soft)', borderRadius: 4, background: 'var(--bg-surface)' }}>
              <div style={{ fontSize: 10.2, color: 'var(--text-dim)' }}>{lbl}</div>
              <div className="mono tnum" style={{ fontSize: 12.6, fontWeight: 600, marginTop: 2 }}>{val}</div>
            </div>
          ))}
        </div>
        {history.length > 1 && (
          <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(220px, 1fr))', gap: 10, padding: '0 12px 12px' }}>
            <div style={{ border: '1px solid var(--border-soft)', borderRadius: 4, padding: '6px 10px', background: 'var(--bg-input)' }}>
              <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 10.2, color: 'var(--text-dim)', marginBottom: 4 }}>
                <span>История CPU (последние {history.length})</span>
                <span className="mono tnum">пик {peakCpu.toFixed(1)}%</span>
              </div>
              <div style={{ display: 'flex', alignItems: 'flex-end', gap: 2, height: 28 }}>
                {history.slice(-32).map((pt, i) => {
                  const maxC = Math.max(10, peakCpu);
                  const h = Math.max(10, Math.round((pt.totalCpu / maxC) * 100));
                  const color = pt.totalCpu >= 20 ? 'var(--rose)' : pt.totalCpu >= 8 ? 'var(--amber)' : 'var(--accent)';
                  return (
                    <div
                      key={`${pt.ts}-${i}`}
                      title={`${new Date(pt.ts).toLocaleTimeString('ru-RU')} · CPU ${pt.totalCpu.toFixed(1)}%`}
                      style={{ flex: 1, height: `${h}%`, background: color, borderRadius: 1, opacity: 0.85 }}
                    />
                  );
                })}
              </div>
            </div>
            <div style={{ border: '1px solid var(--border-soft)', borderRadius: 4, padding: '6px 10px', background: 'var(--bg-input)' }}>
              <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 10.2, color: 'var(--text-dim)', marginBottom: 4 }}>
                <span>История RAM (последние {history.length})</span>
                <span className="mono tnum">пик {peakRam.toFixed(0)} MB</span>
              </div>
              <div style={{ display: 'flex', alignItems: 'flex-end', gap: 2, height: 28 }}>
                {history.slice(-32).map((pt, i) => {
                  const maxR = Math.max(50, peakRam);
                  const h = Math.max(10, Math.round((pt.totalRam / maxR) * 100));
                  return (
                    <div
                      key={`${pt.ts}-${i}`}
                      title={`${new Date(pt.ts).toLocaleTimeString('ru-RU')} · RAM ${pt.totalRam.toFixed(1)} MB (UI ${pt.uiRam}, MatriX ${pt.mtxRam}, rqbit ${pt.rqRam})`}
                      style={{ flex: 1, height: `${h}%`, background: 'var(--emerald)', borderRadius: 1, opacity: 0.82 }}
                    />
                  );
                })}
              </div>
            </div>
          </div>
        )}
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span>Активные процессы и память (дерево AsrX · {sortedProcesses.length})</span>
          <div style={{ display: 'flex', gap: 5, flexWrap: 'wrap' }}>
            {([
              ['ram', 'По RAM'],
              ['cpu', 'По CPU'],
              ['pid', 'По PID'],
            ] as const).map(([id, label]) => (
              <UiButton key={id} size="xs" variant={procSort === id ? 'accent' : 'default'} onClick={() => setProcSort(id)}>
                {label}
              </UiButton>
            ))}
            <UiButton
              size="xs"
              onClick={() =>
                copyText(
                  sortedProcesses
                    .map((p) => `PID ${p.pid} (PPID ${p.parent_pid}) [${p.role}] ${p.name} — CPU ${p.cpu_pct.toFixed(1)}% · ${typeof p.private_mb === 'number' ? `Private ${p.private_mb.toFixed(1)} MB · ` : ''}WS ${p.ram_mb.toFixed(1)} MB · Virt ${p.virtual_mb.toFixed(1)} MB`)
                    .join('\n'),
                  'Таблица процессов скопирована'
                )
              }
            >
              Копировать
            </UiButton>
          </div>
        </div>
        <div style={{ overflow: 'auto', maxHeight: 260 }}>
          {sortedProcesses.length === 0 ? (
            <div style={{ padding: 14, fontSize: 11.4, color: 'var(--text-muted)', textAlign: 'center' }}>
              Список процессов появится после обновления в Tauri v2 (в предпросмотре недоступно).
            </div>
          ) : (
            <table className="argus-table" style={{ fontSize: 11.2 }}>
              <thead>
                <tr>
                  <th style={{ width: 68 }}><div className="th-in r">PID</div></th>
                  <th style={{ width: 68 }}><div className="th-in r">PPID</div></th>
                  <th><div className="th-in">Процесс</div></th>
                  <th style={{ width: 92 }}><div className="th-in c">Роль</div></th>
                  <th style={{ width: 78 }}><div className="th-in r">CPU %</div></th>
                  <th style={{ width: 150 }}><div className="th-in r">{hasPrivateRam ? 'Private (МБ)' : 'RAM (МБ)'}</div></th>
                  {hasPrivateRam && <th style={{ width: 74 }}><div className="th-in r">WS МБ</div></th>}
                  <th style={{ width: 88 }}><div className="th-in r">Вирт. МБ</div></th>
                  <th style={{ width: 76 }}><div className="th-in c">Статус</div></th>
                </tr>
              </thead>
              <tbody>
                {sortedProcesses.map((p) => {
                  const mainMem = typeof p.private_mb === 'number' ? p.private_mb : p.ram_mb;
                  const pct = Math.max(4, Math.round((mainMem / maxProcRam) * 100));
                  return (
                    <tr key={p.pid}>
                      <td className="mono tnum" style={{ textAlign: 'right', color: 'var(--text-dim)' }}>{p.pid}</td>
                      <td className="mono tnum" style={{ textAlign: 'right', color: 'var(--text-dim)' }}>{p.parent_pid}</td>
                      <td className="mono" style={{ fontSize: 10.8 }}>{p.name}</td>
                      <td style={{ textAlign: 'center' }}>
                        <UiBadge
                          tone={
                            p.role === 'UI' || p.role === 'MatriX'
                              ? 'accent'
                              : p.role === 'WebView2'
                                ? 'amber'
                                : 'emerald'
                          }
                        >
                          {p.role}
                        </UiBadge>
                      </td>
                      <td
                        className="mono tnum"
                        style={{
                          textAlign: 'right',
                          color: p.cpu_pct >= 10 ? 'var(--rose)' : p.cpu_pct >= 3 ? 'var(--amber)' : 'var(--text)',
                        }}
                      >
                        {p.cpu_pct.toFixed(1)}%
                      </td>
                      <td>
                        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                          <div style={{ flex: 1, height: 4, borderRadius: 2, background: 'var(--track-bg)', overflow: 'hidden' }}>
                            <div style={{ width: `${pct}%`, height: '100%', background: 'var(--emerald)' }} />
                          </div>
                          <span className="mono tnum" style={{ width: 50, textAlign: 'right' }}>{mainMem.toFixed(1)}</span>
                        </div>
                      </td>
                      {hasPrivateRam && (
                        <td className="mono tnum" style={{ textAlign: 'right', color: 'var(--text-dim)' }}>{p.ram_mb.toFixed(1)}</td>
                      )}
                      <td className="mono tnum" style={{ textAlign: 'right', color: 'var(--text-muted)' }}>{p.virtual_mb.toFixed(0)}</td>
                      <td style={{ textAlign: 'center', color: 'var(--text-dim)', fontSize: 10.4 }}>{p.status}</td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
        </div>
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span style={{ color: snapshot?.crash_log_exists ? 'var(--rose)' : 'var(--emerald)' }}>
            {snapshot?.crash_log_exists ? 'crash.log: обнаружены записи падения' : 'crash.log: чист (падений не зафиксировано)'}
          </span>
          <div style={{ display: 'flex', gap: 6 }}>
            <UiButton size="xs" onClick={() => setShowLogViewer((v) => !v)}>
              {showLogViewer ? 'Скрыть torrserver-ui.log' : 'Показать torrserver-ui.log'}
            </UiButton>
            {snapshot?.crash_log_exists && (
              <UiButton size="xs" onClick={() => void handleClearCrash()}>
                Очистить crash.log
              </UiButton>
            )}
          </div>
        </div>
        {snapshot?.crash_log_exists && snapshot.crash_log_content && (
          <pre className="json-box mono" style={{ margin: 12, maxHeight: 130, fontSize: 10.6 }}>
            {snapshot.crash_log_content}
          </pre>
        )}
        {showLogViewer && (
          <div style={{ borderTop: '1px solid var(--border)', padding: 12, display: 'flex', flexDirection: 'column', gap: 8 }}>
            <div style={{ display: 'flex', gap: 5, flexWrap: 'wrap', alignItems: 'center' }}>
              {([
                ['app', 'torrserver-ui.log'],
                ['vpn', 'amnezia-box.log'],
                ['vpn_check', 'AWG check'],
                ['tor', 'tor.log'],
                ['crash', 'crash.log'],
              ] as const).map(([id, label]) => (
                <UiButton key={id} size="xs" variant={logSource === id ? 'primary' : 'default'} onClick={() => setLogSource(id)}>
                  {label}
                </UiButton>
              ))}
            </div>
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}>
              {(['ALL', 'INFO', 'WARN', 'ERROR'] as const).map((lvl) => (
                <UiButton key={lvl} size="xs" variant={logLevel === lvl ? 'accent' : 'default'} onClick={() => setLogLevel(lvl)}>
                  {lvl}
                </UiButton>
              ))}
              <UiButton
                size="xs"
                onClick={() => (logSource === 'app' ? void refreshSnapshot() : void loadSourceLog(logSource))}
              >
                Обновить файл
              </UiButton>
              <UiButton size="xs" onClick={() => copyText(logLines.join('\n'), `Журнал ${logSource} скопирован`)}>
                Копировать
              </UiButton>
            </div>
            <pre className="json-box mono" style={{ maxHeight: 210, fontSize: 10.6 }}>{logLines.join('\n')}</pre>
          </div>
        )}
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span>Автопроверка системы</span>
          <div style={{ display: 'flex', gap: 6 }}>
            <UiButton
              size="xs"
              onClick={() =>
                copyText(
                  selfChecks.map((i) => `${i.status} ${i.label}: ${i.detail}`).join('\n'),
                  'Отчёт автопроверки скопирован'
                )
              }
            >
              Копировать
            </UiButton>
            <UiButton size="xs" variant="primary" disabled={checking} onClick={() => void runSelfCheck(true)}>
              {checking ? 'Проверка…' : 'Проверить сейчас'}
            </UiButton>
          </div>
        </div>
        <div style={{ padding: '4px 0' }}>
          {selfChecks.length === 0 ? (
            <div style={{ padding: '10px 14px', fontSize: 11.4, color: 'var(--text-muted)' }}>
              Выполняется проверка компонентов…
            </div>
          ) : (
            selfChecks.map((c) => (
              <div key={c.id} style={{ display: 'flex', alignItems: 'center', gap: 10, padding: '6px 14px', borderBottom: '1px solid var(--border-soft)', fontSize: 11.4 }}>
                <UiBadge tone={c.status === 'OK' ? 'emerald' : c.status === 'ERROR' ? 'rose' : 'amber'}>
                  {c.status}
                </UiBadge>
                <strong style={{ minWidth: 220 }}>{c.label}</strong>
                <span style={{ color: 'var(--text-muted)' }}>{c.detail}</span>
              </div>
            ))
          )}
        </div>
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span>Реальный монитор · операции, перебор и логи</span>
          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
            <UiButton size="xs" onClick={async () => onToast(await tauriBridge.revealUserDataFolder())}>
              Папка UserData
            </UiButton>
          </div>
        </div>
        <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', padding: '8px 12px', borderBottom: '1px solid var(--border)', alignItems: 'center' }}>
          <input
            type="text"
            className="argus-inp"
            style={{ flex: 1, minWidth: 200, height: 24, fontSize: 11 }}
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="Поиск по шагу, ошибке, источнику или #trace_id…"
          />
          <UiBadge>Активных: {runningCount}</UiBadge>
          <UiBadge>Буфер: {activeEvents.length} / 10 000</UiBadge>
          <UiBadge>По фильтру: {filteredEvents.length}</UiBadge>
        </div>
        {highlightTraceId && (
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8, padding: '6px 12px', background: 'rgba(var(--accent-rgb), 0.14)', borderBottom: '1px solid rgba(var(--accent-rgb), 0.35)', fontSize: 11.2 }}>
            <span>
              Активен фильтр по одной цепочке: <span className="mono">{highlightTraceId}</span> (остальные события сессии скрыты)
            </span>
            <UiButton size="xs" variant="primary" onClick={() => onClearHighlightTraceId?.()}>
              Показать всю сессию
            </UiButton>
          </div>
        )}
        <div style={{ display: 'flex', gap: 5, flexWrap: 'wrap', padding: '8px 12px', borderBottom: '1px solid var(--border)' }}>
          <UiButton size="xs" variant={scope === 'session' ? 'primary' : 'default'} onClick={() => setScope('session')}>
            Текущая сессия ({sessionEvents.length})
          </UiButton>
          <UiButton size="xs" variant={scope === 'all' ? 'primary' : 'default'} onClick={() => setScope('all')}>
            Вся история ({activeEvents.length})
          </UiButton>
          {([
            ['all', 'Все'],
            ['running', 'В работе'],
            ['retry', 'Перебор'],
            ['error', 'Ошибки'],
            ['slow', 'Медленные'],
            ['ok', 'Успех'],
          ] as const).map(([id, label]) => (
            <UiButton key={id} size="xs" variant={filter === id ? 'accent' : 'default'} onClick={() => setFilter(id)}>
              {label}
            </UiButton>
          ))}
          <UiButton
            size="xs"
            variant={deepLog ? 'accent' : 'default'}
            onClick={() => {
              const next = !deepLog;
              setDeepLog(next);
              setDeepLogEnabled(next);
              onToast(next ? 'Глубокий лог включён (все IPC на эту сессию)' : 'Глубокий лог выключен (умный минимум)');
            }}
            title="Записывать все нефоновые IPC-команды с временем выполнения (только до перезапуска)"
          >
            {deepLog ? 'Глубокий лог: Вкл' : 'Глубокий лог'}
          </UiButton>
          <UiButton size="xs" variant={grouped ? 'accent' : 'default'} onClick={() => setGrouped((v) => !v)}>Группировать</UiButton>
          <UiButton size="xs" variant={paused ? 'accent' : 'default'} onClick={handleTogglePause}>{paused ? 'Возобновить' : 'Пауза'}</UiButton>
          <UiButton size="xs" variant={autoscroll ? 'accent' : 'default'} onClick={() => setAutoscroll((v) => !v)}>Автоскролл</UiButton>
          <UiButton
            size="xs"
            variant="primary"
            onClick={() => {
              void buildFullSessionLogText(scopedEvents).then(({ text, count }) => {
                copyText(text, `Текущая сессия с паспортом скопирована (${count} строк)`);
              });
            }}
          >
            Копировать сессию
          </UiButton>
          <UiButton
            size="xs"
            variant={sessionShotCount > 0 ? 'accent' : 'default'}
            onClick={() => onCopySessionScreenshot?.()}
            title="Скопировать все скриншоты текущей сессии в буфер обмена (если их несколько — склеиваются по вертикали)"
          >
            Копировать скриншот ({sessionShotCount})
          </UiButton>
          <UiButton
            size="xs"
            onClick={() => onCaptureScreenshot?.()}
            title="Снять полный снимок окна и привязать к текущей позиции в мониторе (F9)"
          >
            Снимок (F9)
          </UiButton>
          <UiButton
            size="xs"
            onClick={() =>
              copyText(
                filteredEvents.map((e, idx) => formatEventLine(e, idx + 1, true)).join('\n'),
                `Лог монитора скопирован (${filteredEvents.length} строк)`
              )
            }
          >
            Копировать фильтр
          </UiButton>
          <UiButton size="xs" onClick={() => tauriBridge.clearActivity()}>Очистить</UiButton>
        </div>
        <div ref={tableWrapRef} style={{ overflow: 'auto', maxHeight: 340 }}>
          {displayEvents.length === 0 ? (
            <div style={{ padding: 16, fontSize: 11.4, color: 'var(--text-muted)', textAlign: 'center' }}>
              Пока нет событий, соответствующих фильтру. Запустите поиск, проверку или раздачу.
            </div>
          ) : (
            <table className="argus-table" style={{ fontSize: 11.4 }}>
              <thead>
                <tr>
                  <th style={{ width: 92 }}><div className="th-in">Время</div></th>
                  <th style={{ width: 150 }}><div className="th-in">Цепочка</div></th>
                  <th style={{ width: 88 }}><div className="th-in">Модуль</div></th>
                  <th style={{ width: 78 }}><div className="th-in c">Статус</div></th>
                  <th><div className="th-in">Шаг / Сообщение</div></th>
                  <th style={{ width: 58 }}><div className="th-in c">Кадр</div></th>
                  <th style={{ width: 120 }}><div className="th-in">Источник</div></th>
                  <th style={{ width: 72 }}><div className="th-in r">мс</div></th>
                </tr>
              </thead>
              <tbody>
                {displayEvents.slice(0, visibleLimit).map((ev) => (
                  <tr key={`${ev.id}-${ev.trace_id}`} title={ev.details || ev.message}>
                    <td className="mono tnum" style={{ color: 'var(--text-dim)' }}>
                      {new Date(ev.timestamp_ms).toLocaleTimeString('ru-RU')}
                    </td>
                    <td>{ev.action_title}</td>
                    <td style={{ color: 'var(--text-muted)' }}>{ev.module}</td>
                    <td style={{ textAlign: 'center' }}>
                      <UiBadge
                        tone={
                          ev.status === 'ok'
                            ? 'emerald'
                            : ev.status === 'warn' || ev.status === 'retry'
                              ? 'amber'
                              : ev.status === 'error'
                                ? 'rose'
                                : 'accent'
                        }
                      >
                        {ev.status}
                      </UiBadge>
                    </td>
                    <td>{ev.message}</td>
                    <td style={{ textAlign: 'center' }}>
                      {ev.screenshot_path ? (
                        <button
                          type="button"
                          className="btn-icon accent"
                          title={`Открыть скриншот (${ev.screenshot_path})`}
                          onClick={async (e) => {
                            e.stopPropagation();
                            try {
                              const url = await tauriBridge.readScreenshotDataUrl(ev.screenshot_path!);
                              if (!url) {
                                onToast('Файл скриншота недоступен (доступно в Tauri v2)');
                                return;
                              }
                              setShotPreview({
                                url,
                                title: `${new Date(ev.timestamp_ms).toLocaleTimeString('ru-RU')} · ${ev.message}`,
                                path: ev.screenshot_path!,
                              });
                            } catch (err) {
                              onToast(`Скриншот: ${err instanceof Error ? err.message : String(err)}`);
                            }
                          }}
                        >
                          <ArgusIcon name="camera" size={13} />
                        </button>
                      ) : (
                        <span style={{ color: 'var(--text-dim)' }}>—</span>
                      )}
                    </td>
                    <td className="mono" style={{ fontSize: 10.6, color: 'var(--text-muted)' }}>{ev.source}</td>
                    <td
                      className="mono tnum"
                      style={{
                        textAlign: 'right',
                        background: ev.duration_ms > 2000 ? 'rgba(251, 113, 133, 0.16)' : ev.duration_ms > 500 ? 'rgba(217, 119, 6, 0.16)' : undefined,
                        color: ev.duration_ms > 2000 ? 'var(--rose)' : ev.duration_ms > 500 ? 'var(--amber)' : 'var(--text)',
                      }}
                    >
                      {ev.duration_ms}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
          {displayEvents.length > visibleLimit && (
            <div style={{ display: 'flex', justifyContent: 'center', gap: 8, padding: 8, borderTop: '1px solid var(--border-soft)' }}>
              <UiButton size="xs" onClick={() => setVisibleLimit((v) => v + 500)}>
                Показать ещё 500 ({displayEvents.length - visibleLimit} скрыто)
              </UiButton>
              <UiButton size="xs" onClick={() => setVisibleLimit(displayEvents.length)}>
                Показать все ({displayEvents.length})
              </UiButton>
            </div>
          )}
        </div>
      </section>

      {shotPreview && (
        <div className="modal-backdrop" onClick={(e) => e.target === e.currentTarget && setShotPreview(null)}>
          <div className="shot-preview-modal">
            <div className="modal-head">
              <strong style={{ fontSize: 12.5 }}>{shotPreview.title}</strong>
              <div style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
                <UiButton
                  size="xs"
                  variant="primary"
                  onClick={() => onCopySessionScreenshot?.()}
                >
                  Копировать все снимки сессии ({sessionShotCount})
                </UiButton>
                <button type="button" className="btn-icon" onClick={() => setShotPreview(null)}>
                  <ArgusIcon name="x" size={14} />
                </button>
              </div>
            </div>
            <div className="modal-body" style={{ alignItems: 'center' }}>
              <img src={shotPreview.url} alt={shotPreview.title} className="shot-preview-img" />
              <div className="mono" style={{ fontSize: 10.6, color: 'var(--text-muted)', wordBreak: 'break-all' }}>
                {shotPreview.path}
              </div>
            </div>
          </div>
        </div>
      )}
    </>
  );
};
