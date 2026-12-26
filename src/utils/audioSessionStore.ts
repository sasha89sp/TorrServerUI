/**
 * Local persistence for audio playback sessions across restarts
 * (Hum, LibreGet, and My Wave). Stores queue (capped), active track,
 * exact playback position, and playing/paused flag.
 */

import { mirrorUiStateKey } from './portableUiState';

export type AudioOwnerId = 'music' | 'hum' | 'libreget';

const OWNER_KEY = 'asrx.last_audio_owner.v1';
const SESSION_PREFIX = 'asrx.audio_session.v1.';

export interface StoredAudioSession<TItem> {
  queue: TItem[];
  currentIndex: number;
  progressSec: number;
  durationSec?: number;
  wasPlaying: boolean;
  savedAt: number;
}

export function readLastAudioOwner(): AudioOwnerId | null {
  try {
    const raw = window.localStorage.getItem(OWNER_KEY);
    if (raw === 'music' || raw === 'hum' || raw === 'libreget') return raw;
  } catch {
    // ignore
  }
  return null;
}

export function writeLastAudioOwner(owner: AudioOwnerId): void {
  try {
    window.localStorage.setItem(OWNER_KEY, owner);
    mirrorUiStateKey(OWNER_KEY, owner);
  } catch {
    // ignore
  }
}

export function loadAudioSession<TItem>(owner: AudioOwnerId): StoredAudioSession<TItem> | null {
  try {
    const raw = window.localStorage.getItem(SESSION_PREFIX + owner);
    if (!raw) return null;
    const p = JSON.parse(raw) as Partial<StoredAudioSession<TItem>>;
    if (!Array.isArray(p.queue) || p.queue.length === 0) return null;
    const idx = typeof p.currentIndex === 'number' ? p.currentIndex : 0;
    if (idx < 0 || idx >= p.queue.length) return null;
    return {
      queue: p.queue,
      currentIndex: idx,
      progressSec: typeof p.progressSec === 'number' && Number.isFinite(p.progressSec) ? Math.max(0, p.progressSec) : 0,
      durationSec: typeof p.durationSec === 'number' && Number.isFinite(p.durationSec) ? Math.max(0, p.durationSec) : undefined,
      wasPlaying: Boolean(p.wasPlaying),
      savedAt: typeof p.savedAt === 'number' ? p.savedAt : Date.now(),
    };
  } catch {
    return null;
  }
}

export function saveAudioSession<TItem>(owner: AudioOwnerId, session: StoredAudioSession<TItem>): void {
  try {
    if (session.queue.length === 0 || session.currentIndex < 0) {
      window.localStorage.removeItem(SESSION_PREFIX + owner);
      return;
    }
    const cappedQueue = session.queue.slice(0, 60);
    const cappedIdx = Math.min(session.currentIndex, cappedQueue.length - 1);
    const payload: StoredAudioSession<TItem> = {
      ...session,
      queue: cappedQueue,
      currentIndex: cappedIdx,
      savedAt: Date.now(),
    };
    const raw = JSON.stringify(payload);
    window.localStorage.setItem(SESSION_PREFIX + owner, raw);
    mirrorUiStateKey(SESSION_PREFIX + owner, raw);
  } catch {
    // Ignore quota errors
  }
}
