/**
 * Mirrors key localStorage UI state entries into portable `UserData/ui_state.json`
 * (via Tauri IPC) so copying the program folder to another PC preserves tabs,
 * search filters, active tracks/positions, and checked metadata timestamps.
 */

import { isTauriRuntime, invokeTauri } from '../api/tauriBridge';
import { invalidateTabStateMemCache } from './tabStateStore';

const pendingPatch = new Map<string, string>();
let flushTimer: number | null = null;
let listenersInstalled = false;
let hydrated = false;

function dispatchFlush(): void {
  if (flushTimer !== null) {
    window.clearTimeout(flushTimer);
    flushTimer = null;
  }
  if (!isTauriRuntime() || pendingPatch.size === 0) return;
  const patch: Record<string, string> = {};
  for (const [k, v] of pendingPatch.entries()) {
    patch[k] = v;
  }
  pendingPatch.clear();
  void invokeTauri<number>('save_ui_state', { patch }).catch(() => undefined);
}

function ensureListeners(): void {
  if (listenersInstalled || typeof window === 'undefined') return;
  listenersInstalled = true;
  window.addEventListener('beforeunload', dispatchFlush);
  window.addEventListener('pagehide', dispatchFlush);
}

export function mirrorUiStateKey(key: string, jsonValue: string): void {
  if (!isTauriRuntime()) return;
  ensureListeners();
  pendingPatch.set(key, jsonValue);
  if (flushTimer !== null) window.clearTimeout(flushTimer);
  flushTimer = window.setTimeout(dispatchFlush, 1200);
}

export async function initPortableUiState(): Promise<void> {
  if (hydrated || !isTauriRuntime()) return;
  hydrated = true;
  ensureListeners();
  try {
    const remote = await invokeTauri<Record<string, string>>('load_ui_state');
    let imported = 0;
    for (const [k, v] of Object.entries(remote || {})) {
      if (typeof v !== 'string') continue;
      if (window.localStorage.getItem(k) === null) {
        window.localStorage.setItem(k, v);
        imported += 1;
      }
    }
    if (imported > 0) {
      invalidateTabStateMemCache();
      window.dispatchEvent(new CustomEvent('asrx:ui-state-hydrated', { detail: { count: imported } }));
    }
  } catch {
    // ignore IPC errors in older runtimes
  }
}
