use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;

use crate::crypto::{blake3_file_hex, QuorumSigned};
use crate::error::{P2pError, P2pResult};
use crate::updater::manifests::{
    normalize_blake3_hex, AppRelease, BootstrapConfig, IndexSnapshot, IndexSnapshotManifest,
};
use crate::updater::quorum::QuorumVerifier;

pub type UpdaterFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Transport abstraction supplied by `crates/app` using `VpnBackend` (Direct -> AmneziaWG -> Tor).
pub trait BootstrapFetcher: Send + Sync {
    fn fetch_bytes<'a>(&'a self, urls: &'a [String]) -> UpdaterFuture<'a, P2pResult<Vec<u8>>>;
    fn fetch_dns_txt<'a>(&'a self, domain: &'a str) -> UpdaterFuture<'a, P2pResult<Vec<String>>>;
}

/// Optional P2P blob wave source (backed by `network/files.rs` `FileTransferClient` / `ALPN_FILES`)
/// tried before falling back to GitHub Releases / HTTP mirrors.
pub trait P2pUpdateWaveSource: Send + Sync {
    fn fetch_verified_blob<'a>(
        &'a self,
        blake3_hex: &'a str,
        expected_size: u64,
        dest_path: &'a Path,
    ) -> UpdaterFuture<'a, P2pResult<PathBuf>>;
}

/// High-level index & bootstrap synchronization contract.
pub trait IndexSyncService: Send + Sync {
    fn refresh_bootstrap<'a>(
        &'a self,
        repo_and_mirrors: &'a [String],
    ) -> UpdaterFuture<'a, P2pResult<BootstrapConfig>>;

    fn sync_base_index<'a>(
        &'a self,
        manifest: &'a IndexSnapshotManifest,
    ) -> UpdaterFuture<'a, P2pResult<u64>>;

    fn apply_deltas<'a>(
        &'a self,
        deltas: &'a [crate::updater::manifests::IndexDeltaManifest],
    ) -> UpdaterFuture<'a, P2pResult<usize>>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerifiedSourceKind {
    P2pWave,
    GitHubOrMirror,
    LocalCache,
}

#[derive(Debug, Clone)]
pub struct StagedArtifact {
    pub path: PathBuf,
    pub blake3_hex: String,
    pub file_size: u64,
    pub source: VerifiedSourceKind,
}

/// Builds the ordered list of cold-start `bootstrap.json` URLs from an editable `owner/repo`
/// slug plus custom fallback mirrors.
pub fn build_bootstrap_urls(repo_slug: &str, extra_mirrors: &[String]) -> Vec<String> {
    let mut urls = Vec::new();
    let trimmed = repo_slug.trim().trim_matches('/');
    if !trimmed.is_empty() && trimmed.contains('/') {
        urls.push(format!(
            "https://github.com/{trimmed}/releases/latest/download/bootstrap.json"
        ));
    }
    for m in extra_mirrors {
        let u = m.trim();
        if !u.is_empty() && !urls.iter().any(|existing| existing == u) {
            urls.push(u.to_string());
        }
    }
    urls
}

/// Fetches `bootstrap.json` via cold-start fallback chain:
/// 1) GitHub Releases / custom mirrors via `BootstrapFetcher` (Direct -> AmneziaWG -> Tor),
/// 2) DNS TXT records containing base64/JSON signed `bootstrap.json` pointers or inline envelopes,
/// 3) Verified local `bootstrap_cache.json`.
pub async fn resolve_cold_start_bootstrap(
    verifier: &QuorumVerifier,
    fetcher: &dyn BootstrapFetcher,
    bootstrap_urls: &[String],
    dns_txt_domains: &[String],
    cache_path: &Path,
) -> P2pResult<(BootstrapConfig, VerifiedSourceKind)> {
    if !bootstrap_urls.is_empty() {
        if let Ok(raw) = fetcher.fetch_bytes(bootstrap_urls).await {
            if let Ok(signed) = serde_json::from_slice::<QuorumSigned<BootstrapConfig>>(&raw) {
                if let Ok(cfg) = verifier.save_verified_bootstrap_cache(cache_path, &signed) {
                    return Ok((cfg, VerifiedSourceKind::GitHubOrMirror));
                }
            }
        }
    }

    for domain in dns_txt_domains {
        let Ok(records) = fetcher.fetch_dns_txt(domain).await else {
            continue;
        };
        let discovered_urls: Vec<String> = records
            .iter()
            .filter_map(|txt| {
                let t = txt.trim();
                if t.starts_with("https://") || t.starts_with("http://") {
                    Some(t.to_string())
                } else {
                    t.strip_prefix("asrx-bootstrap=").map(|u| u.trim().to_string())
                }
            })
            .collect();
        if !discovered_urls.is_empty() {
            if let Ok(raw) = fetcher.fetch_bytes(&discovered_urls).await {
                if let Ok(signed) = serde_json::from_slice::<QuorumSigned<BootstrapConfig>>(&raw) {
                    if let Ok(cfg) = verifier.save_verified_bootstrap_cache(cache_path, &signed) {
                        return Ok((cfg, VerifiedSourceKind::GitHubOrMirror));
                    }
                }
            }
        }
    }

    if !cache_path.is_file() {
        return Err(P2pError::NetworkUnavailable(
            "bootstrap.json пока не опубликован на GitHub/DNS; локальный кэш отсутствует. Используется встроенный relay iroh (n0) и mDNS в LAN.".into(),
        ));
    }
    let cached = verifier.load_verified_bootstrap_cache(cache_path)?;
    Ok((cached, VerifiedSourceKind::LocalCache))
}

/// Stages an `AppRelease` binary into `staging_dir` WITHOUT applying/replacing the running executable.
/// Tries P2P wave (`files.rs`) first if available, then falls back to GitHub Releases / mirrors.
/// Strictly verifies `BLAKE3` + exact byte length before returning `StagedArtifact`.
pub async fn stage_verified_app_release(
    verifier: &QuorumVerifier,
    release: &AppRelease,
    staging_dir: &Path,
    p2p_source: Option<&dyn P2pUpdateWaveSource>,
    http_fetcher: Option<&dyn BootstrapFetcher>,
) -> P2pResult<StagedArtifact> {
    verifier.verify_app_release(release, None)?;
    let expected_hash = normalize_blake3_hex(&release.blake3_hash)?;
    fs::create_dir_all(staging_dir)?;

    let safe_name = sanitize_release_filename(&release.version, &release.platform);
    let final_path = staging_dir.join(safe_name);
    if final_path.is_file() && verify_file_blake3_and_size(&final_path, &expected_hash, release.file_size).is_ok() {
        return Ok(StagedArtifact {
            path: final_path,
            blake3_hex: expected_hash,
            file_size: release.file_size,
            source: VerifiedSourceKind::LocalCache,
        });
    }

    if let Some(p2p) = p2p_source {
        let part_p2p = final_path.with_extension("p2p.part");
        if p2p
            .fetch_verified_blob(&expected_hash, release.file_size, &part_p2p)
            .await
            .is_ok()
            && verify_file_blake3_and_size(&part_p2p, &expected_hash, release.file_size).is_ok()
        {
            let _ = fs::remove_file(&final_path);
            fs::rename(&part_p2p, &final_path)?;
            return Ok(StagedArtifact {
                path: final_path,
                blake3_hex: expected_hash,
                file_size: release.file_size,
                source: VerifiedSourceKind::P2pWave,
            });
        }
        let _ = fs::remove_file(&part_p2p);
    }

    let Some(fetcher) = http_fetcher else {
        return Err(P2pError::Network(
            "no P2P or HTTP source succeeded for staged AppRelease".into(),
        ));
    };
    if release.download_urls.is_empty() {
        return Err(P2pError::Validation(
            "AppRelease contains no download URLs".into(),
        ));
    }
    let bytes = fetcher.fetch_bytes(&release.download_urls).await?;
    write_and_verify_artifact(&bytes, &final_path, &expected_hash, release.file_size)?;
    Ok(StagedArtifact {
        path: final_path,
        blake3_hex: expected_hash,
        file_size: release.file_size,
        source: VerifiedSourceKind::GitHubOrMirror,
    })
}

/// Stages and cryptographically verifies an `IndexSnapshot` (`.zst` archive) from P2P wave or mirrors.
pub async fn stage_verified_index_snapshot(
    verifier: &mut QuorumVerifier,
    snapshot: &IndexSnapshot,
    staging_dir: &Path,
    p2p_source: Option<&dyn P2pUpdateWaveSource>,
    http_fetcher: Option<&dyn BootstrapFetcher>,
) -> P2pResult<StagedArtifact> {
    verifier.verify_index_snapshot(snapshot)?;
    let expected_hash = normalize_blake3_hex(&snapshot.blake3_hash)?;
    fs::create_dir_all(staging_dir)?;

    let ext = if snapshot.is_delta { "delta.zst" } else { "snapshot.zst" };
    let final_path = staging_dir.join(format!("index_v{}.{ext}", snapshot.index_version));
    if final_path.is_file() && verify_file_blake3_and_size(&final_path, &expected_hash, snapshot.file_size).is_ok() {
        return Ok(StagedArtifact {
            path: final_path,
            blake3_hex: expected_hash,
            file_size: snapshot.file_size,
            source: VerifiedSourceKind::LocalCache,
        });
    }

    if let Some(p2p) = p2p_source {
        let part_p2p = final_path.with_extension("p2p.part");
        if p2p
            .fetch_verified_blob(&expected_hash, snapshot.file_size, &part_p2p)
            .await
            .is_ok()
            && verify_file_blake3_and_size(&part_p2p, &expected_hash, snapshot.file_size).is_ok()
        {
            let _ = fs::remove_file(&final_path);
            fs::rename(&part_p2p, &final_path)?;
            return Ok(StagedArtifact {
                path: final_path,
                blake3_hex: expected_hash,
                file_size: snapshot.file_size,
                source: VerifiedSourceKind::P2pWave,
            });
        }
        let _ = fs::remove_file(&part_p2p);
    }

    let Some(fetcher) = http_fetcher else {
        return Err(P2pError::Network(
            "no P2P or HTTP source available for IndexSnapshot".into(),
        ));
    };
    let bytes = fetcher.fetch_bytes(&snapshot.download_urls).await?;
    write_and_verify_artifact(&bytes, &final_path, &expected_hash, snapshot.file_size)?;
    Ok(StagedArtifact {
        path: final_path,
        blake3_hex: expected_hash,
        file_size: snapshot.file_size,
        source: VerifiedSourceKind::GitHubOrMirror,
    })
}

pub fn verify_file_blake3_and_size(path: &Path, expected_blake3: &str, expected_size: u64) -> P2pResult<()> {
    let meta = fs::metadata(path)?;
    if expected_size > 0 && meta.len() != expected_size {
        return Err(P2pError::HashMismatch {
            expected: format!("{expected_size} bytes"),
            actual: format!("{} bytes", meta.len()),
        });
    }
    let actual_hash = blake3_file_hex(path)?;
    if actual_hash != expected_blake3 {
        return Err(P2pError::HashMismatch {
            expected: expected_blake3.to_string(),
            actual: actual_hash,
        });
    }
    Ok(())
}

fn write_and_verify_artifact(
    bytes: &[u8],
    final_path: &Path,
    expected_hash: &str,
    expected_size: u64,
) -> P2pResult<()> {
    if expected_size > 0 && (bytes.len() as u64) != expected_size {
        return Err(P2pError::HashMismatch {
            expected: format!("{expected_size} bytes"),
            actual: format!("{} bytes", bytes.len()),
        });
    }
    let actual_hash = blake3::hash(bytes).to_hex().to_string();
    if actual_hash != expected_hash {
        return Err(P2pError::HashMismatch {
            expected: expected_hash.to_string(),
            actual: actual_hash,
        });
    }
    let tmp = final_path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    let _ = fs::remove_file(final_path);
    fs::rename(&tmp, final_path)?;
    Ok(())
}

fn sanitize_release_filename(version: &str, platform: &str) -> String {
    let clean_ver: String = version
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
        .collect();
    let lower_plat = platform.to_ascii_lowercase();
    if lower_plat.contains("win") {
        format!("AsrX-{clean_ver}-win64.exe")
    } else if lower_plat.contains("mac") || lower_plat.contains("darwin") {
        format!("AsrX-{clean_ver}-macos.zip")
    } else if lower_plat.contains("android") {
        format!("AsrX-{clean_ver}-android.apk")
    } else {
        format!("AsrX-{clean_ver}-{lower_plat}.bin")
    }
}
