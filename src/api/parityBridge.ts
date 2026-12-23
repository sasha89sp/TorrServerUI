import { invokeTauri, isTauriRuntime } from './tauriBridge';

export interface LanBridgeStatus {
  running: boolean;
  port: number;
  lan_ip: string;
  base_url: string;
  m3u_url: string;
  msx_url: string;
  lampa_plugin_url: string;
}

export interface DlnaTvDevice {
  name: string;
  location: string;
  control_url: string;
}

export interface StorageCategoryItem {
  id: string;
  label: string;
  path: string;
  files_count: number;
  size_bytes: number;
  size_text: string;
  cleanable: boolean;
}

export interface P2pDaemonStatus {
  online: boolean;
  endpoint: string;
  peers_count: number;
  node_id: string;
}

export const parityBridge = {
  async getLanBridgeStatus(): Promise<LanBridgeStatus | null> {
    if (!isTauriRuntime()) return null;
    return invokeTauri<LanBridgeStatus>('lan_bridge_status');
  },
  async startLanBridge(): Promise<LanBridgeStatus> {
    return invokeTauri<LanBridgeStatus>('lan_bridge_start');
  },
  async stopLanBridge(): Promise<LanBridgeStatus> {
    return invokeTauri<LanBridgeStatus>('lan_bridge_stop');
  },
  async discoverTvs(timeoutMs = 2000): Promise<DlnaTvDevice[]> {
    if (!isTauriRuntime()) return [];
    return invokeTauri<DlnaTvDevice[]>('dlna_discover_tvs', { timeoutMs });
  },
  async castUrlToTv(controlUrl: string, mediaUrl: string, title: string): Promise<void> {
    await invokeTauri('dlna_cast_url', { controlUrl, mediaUrl, title });
  },
  async controlTv(controlUrl: string, action: 'play' | 'pause' | 'stop'): Promise<void> {
    await invokeTauri('dlna_control_tv', { controlUrl, action });
  },
  async scanStorageCategories(): Promise<StorageCategoryItem[]> {
    if (!isTauriRuntime()) return [];
    return invokeTauri<StorageCategoryItem[]>('storage_scan_categories');
  },
  async cleanStorageCategory(categoryId: string): Promise<StorageCategoryItem[]> {
    return invokeTauri<StorageCategoryItem[]>('storage_clean_category', { categoryId });
  },
  async createDbBackup(): Promise<string> {
    return invokeTauri<string>('storage_create_db_backup');
  },
  async getP2pDaemonStatus(port = 17890): Promise<P2pDaemonStatus | null> {
    if (!isTauriRuntime()) return null;
    return invokeTauri<P2pDaemonStatus>('p2p_daemon_status', { port });
  },
  async sendP2pDaemonMessage(roomId: string, text: string, port = 17890): Promise<unknown> {
    return invokeTauri('p2p_daemon_send_message', { roomId, text, port });
  },
  async setWindowsSystemProxy(enable: boolean, hostPort: string): Promise<void> {
    await invokeTauri('os_set_system_proxy', { enable, hostPort });
  },
  async setWindowsAutostart(mode: 'off' | 'normal' | 'minimized'): Promise<void> {
    await invokeTauri('os_set_autostart', { mode });
  },
};
