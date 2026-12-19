use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use iroh::protocol::Router;
use iroh::EndpointId;
use iroh_gossip::GossipSender;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use crate::crypto::{MasterStorageKey, QuorumKeySet};
use crate::error::P2pResult;
use crate::hlc::HlcClock;
use crate::network::{
    AntiSpamPolicy, AsrxEndpoint, DevicePowerSnapshot, DiscoveryManager, FileSeedRegistry,
    GossipService, IdentityVault, P2pRuntimePolicy, RoomAntiSpamGuard, RoomSecurityState,
    SyncStore, TitForTatScheduler, TrustGraph, VoteEventPacket, VotingConfig,
};
use crate::storage::{
    checkpoint_truncate_both, ChatDb, HistoryStore, IndexDb, RetentionPolicy, StoragePaths,
    TorrentIndexStorage, UntouchableSet,
};
use crate::types::{RoomRecord, RoomType};
use crate::ui_bridge::commands::{P2pStatusView, P2pUiEvent, P2pUiSink, RoomViewItem};
use crate::updater::{BootstrapConfig, QuorumVerifier};

pub struct P2pWorkerConfig {
    pub paths: StoragePaths,
    pub runtime_policy: P2pRuntimePolicy,
    pub retention_policy: RetentionPolicy,
    pub bootstrap: BootstrapConfig,
    pub quorum_keys: QuorumKeySet,
    pub use_local_minimal_preset: bool,
    pub pow_difficulty_bits: Option<u8>,
}

impl P2pWorkerConfig {
    pub fn portable_default(paths: StoragePaths) -> Self {
        let quorum_keys = crate::updater::default_maintainer_keyset().unwrap_or_else(|_| {
            QuorumKeySet {
                epoch: 1,
                threshold_m: 1,
                guardians: Vec::new(),
            }
        });
        Self {
            paths,
            runtime_policy: P2pRuntimePolicy::default(),
            retention_policy: RetentionPolicy::default(),
            bootstrap: BootstrapConfig::default(),
            quorum_keys,
            use_local_minimal_preset: false,
            pow_difficulty_bits: None,
        }
    }
}

pub(crate) struct ActiveNetwork {
    pub endpoint: AsrxEndpoint,
    pub gossip: GossipService,
    #[allow(dead_code)]
    pub discovery: DiscoveryManager,
    pub router: Router,
    pub file_registry: FileSeedRegistry,
    pub sync_store: SyncStore,
    pub lan_stop_tx: watch::Sender<bool>,
    pub topic_senders: HashMap<String, GossipSender>,
    pub topic_tasks: HashMap<String, JoinHandle<()>>,
    pub session_nonce: u64,
}

pub(crate) struct WorkerState {
    pub cfg: P2pWorkerConfig,
    pub power: DevicePowerSnapshot,
    pub sink: Arc<dyn P2pUiSink>,
    pub chat_db: Option<ChatDb>,
    pub index_db: Option<Arc<IndexDb>>,
    pub master_key: Option<MasterStorageKey>,
    pub identity: Option<IdentityVault>,
    pub clock: HlcClock,
    pub net: Option<ActiveNetwork>,
    pub active_chat_id: String,
    pub trust_graph: TrustGraph,
    pub voting_cfg: VotingConfig,
    pub votes_by_item: HashMap<String, Vec<VoteEventPacket>>,
    pub room_security: HashMap<String, RoomSecurityState>,
    #[allow(dead_code)]
    pub antispam: RoomAntiSpamGuard,
    #[allow(dead_code)]
    pub tft: TitForTatScheduler,
    pub connected_peers: HashSet<String>,
    pub untouchable: UntouchableSet,
    #[allow(dead_code)]
    pub verifier: QuorumVerifier,
    pub last_maintenance_ts: i64,
    pub direct_tx: Option<mpsc::Sender<crate::network::IncomingDirectPacket>>,
    pub peer_evt_tx: Option<mpsc::Sender<(bool, EndpointId)>>,
    pub local_display_name: String,
    pub typing_enabled: bool,
    pub voice_enabled: bool,
}

impl WorkerState {
    pub fn new(
        cfg: P2pWorkerConfig,
        power: DevicePowerSnapshot,
        sink: Arc<dyn P2pUiSink>,
    ) -> Self {
        let untouchable = UntouchableSet::with_defaults(&cfg.paths);
        let verifier = QuorumVerifier::new(cfg.quorum_keys.clone(), 0);
        let trust_graph = seed_trust_graph(&cfg.bootstrap);
        let mut voting_cfg = VotingConfig::default();
        if let Some(bits) = cfg.pow_difficulty_bits {
            voting_cfg.pow_difficulty_bits = bits;
        }
        Self {
            cfg,
            power,
            sink,
            chat_db: None,
            index_db: None,
            master_key: None,
            identity: None,
            clock: HlcClock::new("asrx"),
            net: None,
            active_chat_id: "community-ru".to_string(),
            trust_graph,
            voting_cfg,
            votes_by_item: HashMap::new(),
            room_security: HashMap::new(),
            antispam: RoomAntiSpamGuard::new(AntiSpamPolicy::public_group_default()),
            tft: TitForTatScheduler::new(),
            connected_peers: HashSet::new(),
            untouchable,
            verifier,
            last_maintenance_ts: 0,
            direct_tx: None,
            peer_evt_tx: None,
            local_display_name: String::new(),
            typing_enabled: true,
            voice_enabled: true,
        }
    }

    pub fn ensure_master_key(&mut self) -> P2pResult<MasterStorageKey> {
        if let Some(k) = &self.master_key {
            return Ok(k.clone());
        }
        self.cfg.paths.ensure_dirs()?;
        let key_path = self.cfg.paths.root.join("portable_master.key");
        let loaded = if key_path.is_file() {
            let bytes = fs::read(&key_path)?;
            if bytes.len() == 32 {
                let mut raw = [0u8; 32];
                raw.copy_from_slice(&bytes);
                MasterStorageKey::from_bytes(raw)
            } else {
                let fresh = MasterStorageKey::generate_random()?;
                let _ = fs::write(&key_path, fresh.as_bytes());
                fresh
            }
        } else {
            let fresh = MasterStorageKey::generate_random()?;
            let _ = fs::write(&key_path, fresh.as_bytes());
            fresh
        };
        self.master_key = Some(loaded.clone());
        Ok(loaded)
    }

    pub fn ensure_identity(&mut self) -> P2pResult<IdentityVault> {
        if let Some(id) = &self.identity {
            return Ok(id.clone());
        }
        let mk = self.ensure_master_key()?;
        let now_ts = chrono::Utc::now().timestamp();
        let id_path = &self.cfg.paths.device_identity;
        let vault = if id_path.is_file() {
            match IdentityVault::load_from_disk(id_path, None, Some(&mk)) {
                Ok(v) => v,
                Err(_) => {
                    let fresh = IdentityVault::generate_unique_device(now_ts)?;
                    fresh.save_to_disk(id_path, None, Some(&mk))?;
                    fresh
                }
            }
        } else {
            let fresh = IdentityVault::generate_unique_device(now_ts)?;
            fresh.save_to_disk(id_path, None, Some(&mk))?;
            fresh
        };
        let short = vault.endpoint_id_hex().chars().take(8).collect::<String>();
        self.clock = HlcClock::new(short);
        self.identity = Some(vault.clone());
        Ok(vault)
    }

    pub fn ensure_chat_db(&mut self) -> P2pResult<ChatDb> {
        if let Some(db) = &self.chat_db {
            return Ok(db.clone());
        }
        self.cfg.paths.ensure_dirs()?;
        let db = ChatDb::open(&self.cfg.paths.chat_db)?;
        self.seed_default_rooms(&db);
        if self.local_display_name.is_empty() {
            if let Ok(Some(name)) =
                db.get_local_profile_value(crate::ui_bridge::worker_prefs::PROFILE_DISPLAY_NAME_KEY)
            {
                self.local_display_name = name;
            }
        }
        self.chat_db = Some(db.clone());
        Ok(db)
    }

    pub fn ensure_index_db_if_present(&mut self) -> Option<Arc<IndexDb>> {
        if let Some(db) = &self.index_db {
            return Some(Arc::clone(db));
        }
        if !self.cfg.paths.torrents_index_db.is_file() {
            return None;
        }
        let db = IndexDb::open(&self.cfg.paths.torrents_index_db).ok()?;
        let arc = Arc::new(db);
        self.index_db = Some(Arc::clone(&arc));
        Some(arc)
    }

    fn seed_default_rooms(&self, db: &ChatDb) {
        let should_seed_community = db
            .lock_conn()
            .ok()
            .and_then(|conn| {
                let existing: Option<(String, usize)> = conn
                    .query_row(
                        "SELECT room_type, length(encrypted_room_key) FROM rooms WHERE room_id = 'community-ru'",
                        [],
                        |r| Ok((r.get::<_, String>(0)?, r.get::<_, usize>(1).unwrap_or(0))),
                    )
                    .ok();
                match existing {
                    Some((rt, key_len)) if rt == "public_channel" && key_len == 0 => {
                        let _ = conn.execute(
                            "UPDATE rooms SET room_type = 'private_group' WHERE room_id = 'community-ru'",
                            [],
                        );
                        Some(false)
                    }
                    Some(_) => Some(false),
                    None => Some(true),
                }
            })
            .unwrap_or(true);
        if should_seed_community {
            let community = RoomRecord {
                room_id: "community-ru".to_string(),
                room_type: RoomType::PrivateGroup,
                ttl_days: 90,
                slow_mode_sec: 0,
                max_msg_chars: 4000,
                current_epoch: 1,
                encrypted_room_key: Vec::new(),
                admin_ids: Vec::new(),
                ban_list: Vec::new(),
            };
            let _ = db.upsert_room(&community);
        }

        let catalog_exists = db
            .lock_conn()
            .ok()
            .map(|conn| {
                conn.query_row(
                    "SELECT 1 FROM rooms WHERE room_id = 'catalog:official'",
                    [],
                    |_| Ok(()),
                )
                .is_ok()
            })
            .unwrap_or(false);
        if !catalog_exists {
            let catalog = RoomRecord {
                room_id: "catalog:official".to_string(),
                room_type: RoomType::CatalogRoom,
                ttl_days: 0,
                slow_mode_sec: 0,
                max_msg_chars: 4000,
                current_epoch: 1,
                encrypted_room_key: Vec::new(),
                admin_ids: Vec::new(),
                ban_list: Vec::new(),
            };
            let _ = db.upsert_room(&catalog);
        }
    }

    pub fn emit_status(&mut self) {
        let stats = self
            .ensure_index_db_if_present()
            .and_then(|db| db.stats().ok())
            .unwrap_or_default();
        let (ep_short, ep_full) = self
            .identity
            .as_ref()
            .map(|id| {
                let s = id.endpoint_id().to_string();
                let short = s.chars().take(12).collect::<String>();
                (short, s)
            })
            .unwrap_or_default();
        let paused_reason = match self.cfg.runtime_policy.evaluate(self.power) {
            crate::network::PolicyDecision::Allow => String::new(),
            crate::network::PolicyDecision::Pause(r) => r.to_string(),
        };
        let chat_bytes = fs::metadata(&self.cfg.paths.chat_db)
            .map(|m| m.len())
            .unwrap_or(0);
        let idx_bytes = fs::metadata(&self.cfg.paths.torrents_index_db)
            .map(|m| m.len())
            .unwrap_or(0);
        let blobs_bytes = dir_bytes(&self.cfg.paths.blobs_dir);

        self.sink.emit(P2pUiEvent::StatusChanged(P2pStatusView {
            enabled: self.cfg.runtime_policy.enabled,
            running: self.net.is_some(),
            paused_reason,
            endpoint_id_short: ep_short,
            endpoint_id_full: ep_full,
            connected_peers: self.connected_peers.len() as u32,
            relay_only: self.cfg.runtime_policy.relay_only,
            active_relays: self.cfg.bootstrap.relays.clone(),
            base_index_records: stats.verified_count,
            pending_index_records: stats.pending_count,
            index_epoch: stats.epoch,
            chat_db_bytes: chat_bytes,
            index_db_bytes: idx_bytes,
            blobs_bytes,
            display_name: self.local_display_name.clone(),
        }));
    }

    pub fn emit_peer_prefs(&mut self) {
        if let Ok(db) = self.ensure_chat_db() {
            if let Ok(list) = db.list_peer_prefs() {
                self.sink.emit(P2pUiEvent::PeerPrefsUpdated(list));
            }
        }
    }

    pub fn emit_total_unread(&mut self) {
        if let Ok(db) = self.ensure_chat_db() {
            let total = db.total_unmuted_unread().unwrap_or(0);
            self.sink.emit(P2pUiEvent::TotalUnreadUpdated(total));
        }
    }

    pub fn emit_rooms(&mut self) {
        let Ok(db) = self.ensure_chat_db() else {
            return;
        };
        let prefs_map: HashMap<String, crate::storage::RoomPrefRecord> = db
            .list_room_prefs()
            .unwrap_or_default()
            .into_iter()
            .map(|p| (p.room_id.clone(), p))
            .collect();
        let Ok(conn) = db.lock_conn() else {
            return;
        };
        let mut out = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT room_id, room_type, current_epoch FROM rooms ORDER BY room_id ASC",
        ) {
            if let Ok(mut rows) = stmt.query([]) {
                while let Ok(Some(r)) = rows.next() {
                    let room_id: String = r.get(0).unwrap_or_default();
                    let rtype = RoomType::from_str_lossy(&r.get::<_, String>(1).unwrap_or_default());
                    let display_name = match room_id.as_str() {
                        "community-ru" => "Русскоязычное сообщество".to_string(),
                        "catalog:official" => "Вечный каталог сообщества".to_string(),
                        _ => room_id.clone(),
                    };
                    let group_kind = if rtype == RoomType::CatalogRoom
                        || room_id.starts_with("catalog:")
                    {
                        0u8
                    } else if room_id.starts_with("geo:") || room_id.starts_with("country:") {
                        1u8
                    } else {
                        2u8
                    };
                    let pref = prefs_map.get(&room_id);
                    out.push(RoomViewItem {
                        unread_count: pref.map(|p| p.unread_count).unwrap_or(0),
                        muted: pref.map(|p| p.muted).unwrap_or(false),
                        group_kind,
                        room_id,
                        display_name,
                        room_type: rtype,
                        member_hint: format!("Пиров онлайн: {}", self.connected_peers.len()),
                    });
                }
            }
        }
        drop(conn);
        out.sort_by_key(|r| {
            let pin = match r.room_id.as_str() {
                "catalog:official" => 0u8,
                "community-ru" => 1u8,
                _ => 2u8,
            };
            (r.group_kind, pin)
        });
        self.sink.emit(P2pUiEvent::RoomsUpdated(out));
    }

    pub fn flush_dbs(&self) {
        let _ = checkpoint_truncate_both(self.chat_db.as_ref(), self.index_db.as_deref());
    }
}


fn seed_trust_graph(bootstrap: &BootstrapConfig) -> TrustGraph {
    let mut tg = TrustGraph::default();
    let base_ts = chrono::Utc::now().timestamp().saturating_sub(30 * 86_400);
    for peer in &bootstrap.peers {
        tg.add_anchor_node(&peer.endpoint_id, base_ts);
    }
    tg
}

pub(crate) fn dir_bytes(dir: &PathBuf) -> u64 {
    let Ok(rd) = fs::read_dir(dir) else {
        return 0;
    };
    rd.flatten()
        .filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

pub(crate) fn parse_endpoint_id(raw: &str) -> Option<EndpointId> {
    raw.trim().parse::<EndpointId>().ok()
}
