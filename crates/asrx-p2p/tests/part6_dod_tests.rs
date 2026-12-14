use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use asrx_p2p::crypto::{blake3_hex, GuardianKey, QuorumKeySet, QuorumSigned};
use asrx_p2p::error::{P2pError, P2pResult};
use asrx_p2p::updater::{
    build_bootstrap_urls, resolve_cold_start_bootstrap, sign_canonical_bytes,
    stage_verified_app_release, stage_verified_index_snapshot, AppRelease, BootstrapConfig,
    BootstrapFetcher, BootstrapPeer, DynamicConfigManifest, IndexSnapshot,
    IndexSnapshotManifest, MaintainerRotation, P2pUpdateWaveSource, QuorumVerifier,
    RotationEpochConsensus, UpdaterFuture, VerifiedSourceKind,
};
use ed25519_dalek::SigningKey;

static PART6_SEQ: AtomicU64 = AtomicU64::new(1);

fn temp_test_dir(tag: &str) -> PathBuf {
    let n = PART6_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("asrx_p2p_p6_{tag}_{}_{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn guardian_fixture() -> ([SigningKey; 3], QuorumKeySet) {
    let sk1 = SigningKey::from_bytes(&[11u8; 32]);
    let sk2 = SigningKey::from_bytes(&[22u8; 32]);
    let sk3 = SigningKey::from_bytes(&[33u8; 32]);
    let ks = QuorumKeySet {
        epoch: 1,
        threshold_m: 2,
        guardians: vec![
            GuardianKey {
                id: "g1".into(),
                public_key_ed25519: sk1.verifying_key().to_bytes(),
            },
            GuardianKey {
                id: "g2".into(),
                public_key_ed25519: sk2.verifying_key().to_bytes(),
            },
            GuardianKey {
                id: "g3".into(),
                public_key_ed25519: sk3.verifying_key().to_bytes(),
            },
        ],
    };
    ([sk1, sk2, sk3], ks)
}

struct MockFetcher {
    responses: Mutex<HashMap<String, Vec<u8>>>,
    dns_records: Mutex<HashMap<String, Vec<String>>>,
}

impl MockFetcher {
    fn new() -> Self {
        Self {
            responses: Mutex::new(HashMap::new()),
            dns_records: Mutex::new(HashMap::new()),
        }
    }

    fn insert_url(&self, url: impl Into<String>, body: Vec<u8>) {
        self.responses
            .lock()
            .expect("lock")
            .insert(url.into(), body);
    }

    fn insert_dns(&self, domain: impl Into<String>, records: Vec<String>) {
        self.dns_records
            .lock()
            .expect("lock")
            .insert(domain.into(), records);
    }
}

impl BootstrapFetcher for MockFetcher {
    fn fetch_bytes<'a>(&'a self, urls: &'a [String]) -> UpdaterFuture<'a, P2pResult<Vec<u8>>> {
        Box::pin(async move {
            let map = self.responses.lock().expect("lock");
            for u in urls {
                if let Some(bytes) = map.get(u) {
                    return Ok(bytes.clone());
                }
            }
            Err(P2pError::Network("all mock URLs failed".into()))
        })
    }

    fn fetch_dns_txt<'a>(&'a self, domain: &'a str) -> UpdaterFuture<'a, P2pResult<Vec<String>>> {
        Box::pin(async move {
            let map = self.dns_records.lock().expect("lock");
            map.get(domain)
                .cloned()
                .ok_or_else(|| P2pError::Network(format!("no DNS TXT for {domain}")))
        })
    }
}

struct MockWaveSource {
    blobs: Mutex<HashMap<String, Vec<u8>>>,
}

impl MockWaveSource {
    fn new() -> Self {
        Self {
            blobs: Mutex::new(HashMap::new()),
        }
    }

    fn insert_blob(&self, blake3_hex: impl Into<String>, bytes: Vec<u8>) {
        self.blobs
            .lock()
            .expect("lock")
            .insert(blake3_hex.into(), bytes);
    }
}

impl P2pUpdateWaveSource for MockWaveSource {
    fn fetch_verified_blob<'a>(
        &'a self,
        blake3_hex: &'a str,
        _expected_size: u64,
        dest_path: &'a Path,
    ) -> UpdaterFuture<'a, P2pResult<PathBuf>> {
        Box::pin(async move {
            let data = {
                let map = self.blobs.lock().expect("lock");
                map.get(blake3_hex).cloned()
            };
            let Some(bytes) = data else {
                return Err(P2pError::NotFound(format!("blob {blake3_hex}")));
            };
            fs::write(dest_path, &bytes)?;
            Ok(dest_path.to_path_buf())
        })
    }
}

#[tokio::test]
async fn cold_start_bootstrap_fallback_chain_and_quorum_validation() {
    let dir = temp_test_dir("bootstrap");
    let ([sk1, sk2, _sk3], ks) = guardian_fixture();
    let cache_path = dir.join("bootstrap_cache.json");

    let cfg = BootstrapConfig {
        schema_version: 1,
        epoch: 12,
        issued_at: 1_750_000_000,
        peers: vec![BootstrapPeer {
            endpoint_id: "peer-anchor-1".into(),
            relay_url: Some("https://relay.community.invalid".into()),
            region: Some("ru".into()),
        }],
        relays: vec!["https://relay.community.invalid".into()],
        base_index: IndexSnapshotManifest {
            snapshot_id: "base-v12".into(),
            epoch: 12,
            pack_id: "base".into(),
            zst_blake3: "a".repeat(64),
            zst_size_bytes: 2048,
            record_count: 150_000,
            mirrors: vec!["https://mirror1.invalid/base.zst".into()],
            p2p_blob_hash: None,
        },
        optional_indexes: Vec::new(),
        latest_deltas: Vec::new(),
        tracker_mirrors_override: vec![("rutor".into(), vec!["https://rutor.info".into()])],
    };

    // 1. Primary GitHub/mirror fails (< threshold), DNS TXT points to valid 2-of-3 signed JSON.
    let bad_signed = QuorumSigned::sign_json(&cfg, &[("g1", &sk1)]).expect("sign 1");
    let good_signed = QuorumSigned::sign_json(&cfg, &[("g1", &sk1), ("g2", &sk2)]).expect("sign 2");

    let urls = build_bootstrap_urls("owner/AsrX", &["https://mirror.invalid/bootstrap.json".into()]);
    assert_eq!(urls.len(), 2);

    let fetcher = MockFetcher::new();
    fetcher.insert_url(&urls[0], serde_json::to_vec(&bad_signed).expect("json"));
    fetcher.insert_dns(
        "bootstrap.asrx.invalid",
        vec!["asrx-bootstrap=https://dns-mirror.invalid/bootstrap.json".into()],
    );
    fetcher.insert_url(
        "https://dns-mirror.invalid/bootstrap.json",
        serde_json::to_vec(&good_signed).expect("json"),
    );

    let verifier = QuorumVerifier::new(ks.clone(), 10);
    let (resolved, source) = resolve_cold_start_bootstrap(
        &verifier,
        &fetcher,
        &urls,
        &["bootstrap.asrx.invalid".into()],
        &cache_path,
    )
    .await
    .expect("resolve via dns txt mirror");
    assert_eq!(resolved.epoch, 12);
    assert_eq!(source, VerifiedSourceKind::GitHubOrMirror);
    assert!(cache_path.is_file());

    // 2. When offline, fallback cleanly loads & re-verifies bootstrap_cache.json.
    let offline = MockFetcher::new();
    let (cached, cache_src) = resolve_cold_start_bootstrap(
        &verifier,
        &offline,
        &urls,
        &["bootstrap.asrx.invalid".into()],
        &cache_path,
    )
    .await
    .expect("resolve via local cache");
    assert_eq!(cached.epoch, 12);
    assert_eq!(cache_src, VerifiedSourceKind::LocalCache);

    // 3. Rollback bootstrap epoch (< min_accepted_epoch) is rejected.
    let stricter = QuorumVerifier::new(ks, 13);
    assert!(stricter.verify_bootstrap(&good_signed).is_err());

    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn dynamic_config_index_snapshot_maintainer_rotation_and_staging() {
    let dir = temp_test_dir("updater_wave");
    let ([sk1, sk2, sk3], ks) = guardian_fixture();
    let mut verifier = QuorumVerifier::new(ks, 0);

    // 1. DynamicConfigManifest anti-rollback.
    let mut dcfg = DynamicConfigManifest {
        config_version: 5,
        jacred_urls: vec!["https://jacred.example".into()],
        rutor_mirrors: vec!["https://rutor.example".into()],
        custom_relays: vec!["https://relay.example".into()],
        official_rooms: vec!["catalog:official".into()],
        trust_anchors: Vec::new(),
        signatures: Vec::new(),
    };
    dcfg.signatures = sign_canonical_bytes(&dcfg.canonical_bytes().expect("can"), &[("g1", &sk1), ("g2", &sk2)]);
    verifier
        .verify_dynamic_config_manifest(&dcfg)
        .expect("accept v5");
    assert!(verifier.verify_dynamic_config_manifest(&dcfg).is_err(), "replay v5 rejected");

    // 2. IndexSnapshot & delta mismatch rejection + P2P wave staging.
    let snap_bytes = vec![0x42u8; 4096];
    let snap_hash = blake3_hex(&snap_bytes);
    let mut snap = IndexSnapshot {
        index_version: 10,
        is_delta: false,
        base_version: 0,
        blake3_hash: snap_hash.clone(),
        file_size: snap_bytes.len() as u64,
        download_urls: vec!["https://mirror.invalid/index_v10.zst".into()],
        signatures: Vec::new(),
    };
    snap.signatures = sign_canonical_bytes(&snap.canonical_bytes().expect("can"), &[("g2", &sk2), ("g3", &sk3)]);

    let wave = MockWaveSource::new();
    wave.insert_blob(&snap_hash, snap_bytes.clone());
    let fetcher = MockFetcher::new();
    let staged_snap = stage_verified_index_snapshot(
        &mut verifier,
        &snap,
        &dir.join("staging"),
        Some(&wave),
        Some(&fetcher),
    )
    .await
    .expect("stage snapshot via P2P wave");
    assert_eq!(staged_snap.source, VerifiedSourceKind::P2pWave);
    assert_eq!(verifier.state.index_version, 10);

    // Broken delta base_version must fail cleanly without panics.
    let mut bad_delta = IndexSnapshot {
        index_version: 11,
        is_delta: true,
        base_version: 9,
        blake3_hash: snap_hash.clone(),
        file_size: snap_bytes.len() as u64,
        download_urls: Vec::new(),
        signatures: Vec::new(),
    };
    bad_delta.signatures =
        sign_canonical_bytes(&bad_delta.canonical_bytes().expect("can"), &[("g1", &sk1), ("g3", &sk3)]);
    assert!(verifier.verify_index_snapshot(&bad_delta).is_err());

    // 3. MaintainerRotation + RotationEpochConsensus anti-fork check + AppRelease staging.
    let new_sk1 = SigningKey::from_bytes(&[44u8; 32]);
    let new_sk2 = SigningKey::from_bytes(&[55u8; 32]);
    let new_sk3 = SigningKey::from_bytes(&[66u8; 32]);
    let mut rot = MaintainerRotation {
        rotation_epoch: 2,
        new_pubkeys: vec![
            GuardianKey {
                id: "n1".into(),
                public_key_ed25519: new_sk1.verifying_key().to_bytes(),
            },
            GuardianKey {
                id: "n2".into(),
                public_key_ed25519: new_sk2.verifying_key().to_bytes(),
            },
            GuardianKey {
                id: "n3".into(),
                public_key_ed25519: new_sk3.verifying_key().to_bytes(),
            },
        ],
        new_threshold: 2,
        signatures: Vec::new(),
    };
    rot.signatures = sign_canonical_bytes(&rot.canonical_bytes().expect("can"), &[("g1", &sk1), ("g3", &sk3)]);
    verifier
        .apply_maintainer_rotation(&rot)
        .expect("rotate maintainer keys");
    assert_eq!(verifier.state.rotation_epoch, 2);

    let bin_bytes = vec![0x7Au8; 2048];
    let bin_hash = blake3_hex(&bin_bytes);
    let mut release = AppRelease {
        version: "2.1.0".into(),
        changelog: "P2P wave updater".into(),
        blake3_hash: bin_hash.clone(),
        file_size: bin_bytes.len() as u64,
        platform: "windows".into(),
        rotation_epoch: 2,
        download_urls: vec!["https://github.com/owner/AsrX/releases/download/v2.1.0/AsrX.exe".into()],
        signatures: Vec::new(),
    };
    release.signatures =
        sign_canonical_bytes(&release.canonical_bytes().expect("can"), &[("n1", &new_sk1), ("n2", &new_sk2)]);

    let mut consensus = RotationEpochConsensus::default();
    consensus.record_peer_epoch("p1", 3);
    assert!(
        matches!(
            verifier.verify_app_release(&release, Some((&consensus, 1))),
            Err(P2pError::QuorumFailed(_))
        ),
        "stale rotation_epoch relative to peer consensus must fail"
    );

    // Tampered HTTP bytes must yield HashMismatch.
    fetcher.insert_url(&release.download_urls[0], vec![0x00u8; 2048]);
    let tamper_err = stage_verified_app_release(
        &verifier,
        &release,
        &dir.join("app_stage"),
        None,
        Some(&fetcher),
    )
    .await
    .expect_err("tampered download must fail hash verification");
    assert!(matches!(tamper_err, P2pError::HashMismatch { .. }));

    // Valid HTTP fallback succeeds when P2P wave does not have the blob.
    fetcher.insert_url(&release.download_urls[0], bin_bytes);
    let empty_wave = MockWaveSource::new();
    let staged_app = stage_verified_app_release(
        &verifier,
        &release,
        &dir.join("app_stage"),
        Some(&empty_wave),
        Some(&fetcher),
    )
    .await
    .expect("stage verified release via http fallback");
    assert_eq!(staged_app.source, VerifiedSourceKind::GitHubOrMirror);
    assert!(staged_app.path.is_file());

    let _ = fs::remove_dir_all(&dir);
}
