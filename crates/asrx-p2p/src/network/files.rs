//! BLAKE3 chunked file transfer strictly over direct `iroh` QUIC streams (`ALPN_FILES`, NEVER gossip),
//! lazy download on click, bitmap resume, mandatory minimum seeding gated by `P2pRuntimePolicy`,
//! and live `ChunkChallenge`/`ChunkProof` RPC.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::future::Future;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use iroh::endpoint::Connection;
use iroh::protocol::{AcceptError, ProtocolHandler};
use iroh::EndpointAddr;
use serde::{Deserialize, Serialize};

use crate::crypto::{blake3_file_hex, blake3_hex};
use crate::error::{P2pError, P2pResult};
use crate::network::endpoint::{AsrxEndpoint, ALPN_FILES};
use crate::network::files_tft::chunk_proof_signing_bytes;
use crate::network::identity::IdentityVault;
use crate::network::policy::{DevicePowerSnapshot, P2pRuntimePolicy, PolicyDecision};
use crate::network::protocol::{ChunkChallengePacket, ChunkProofPacket};

pub use crate::network::files_tft::{
    build_chunk_challenge, verify_chunk_proof, ChunkBitmap, FileTicket, MandatorySeedAssetKind,
    PeerSeedingStats, TitForTatScheduler, UploadPriority, UploadQueueTicket,
    DEFAULT_FILE_CHUNK_SIZE, FREERIDER_UPLOAD_CAP_KIB_S,
};

/// Maximum wire frame size on `ALPN_FILES` (chunk + header <= 512 KiB).
pub const MAX_FILE_RPC_FRAME_BYTES: usize = 512 * 1024;

/// Registered local file available for direct chunked serving and `ChunkChallenge` proofs.
#[derive(Debug, Clone)]
pub struct SeededFileEntry {
    pub file_blake3: String,
    pub path: PathBuf,
    pub total_size: u64,
    pub chunk_size: u32,
    pub mandatory_kind: Option<MandatorySeedAssetKind>,
}

/// Evaluates whether mandatory minimum seeding is permitted under `P2pRuntimePolicy`
/// (enforces unmetered Wi-Fi & foreground/charging on Android).
pub fn evaluate_seeding_permission(
    policy: &P2pRuntimePolicy,
    power: DevicePowerSnapshot,
) -> PolicyDecision {
    policy.evaluate(power)
}

/// Wire RPC request sent over direct `iroh` QUIC [`ALPN_FILES`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum FileStreamRequest {
    GetChunk {
        file_blake3: String,
        chunk_index: u32,
    },
    Challenge(ChunkChallengePacket),
}

/// Wire RPC response returned over direct `iroh` QUIC [`ALPN_FILES`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum FileStreamResponse {
    ChunkData {
        chunk_index: u32,
        chunk_blake3: String,
        data: Vec<u8>,
    },
    Proof(ChunkProofPacket),
    Error(String),
}

/// Registry of seeded files (normal attachments + mandatory community assets) serving `ALPN_FILES`.
#[derive(Clone)]
pub struct FileSeedRegistry {
    identity: Arc<IdentityVault>,
    files: Arc<RwLock<HashMap<String, SeededFileEntry>>>,
    policy: Arc<RwLock<P2pRuntimePolicy>>,
    power: Arc<RwLock<DevicePowerSnapshot>>,
}

impl FileSeedRegistry {
    pub fn new(
        identity: IdentityVault,
        policy: P2pRuntimePolicy,
        power: DevicePowerSnapshot,
    ) -> Self {
        Self {
            identity: Arc::new(identity),
            files: Arc::new(RwLock::new(HashMap::new())),
            policy: Arc::new(RwLock::new(policy)),
            power: Arc::new(RwLock::new(power)),
        }
    }

    pub fn update_power(&self, power: DevicePowerSnapshot) {
        let mut g = self.power.write().unwrap_or_else(|e| e.into_inner());
        *g = power;
    }

    pub fn update_policy(&self, policy: P2pRuntimePolicy) {
        let mut g = self.policy.write().unwrap_or_else(|e| e.into_inner());
        *g = policy;
    }

    /// Registers a file on disk for chunked serving and returns its shareable [`FileTicket`].
    pub fn register_file(
        &self,
        path: &Path,
        chunk_size: u32,
        mandatory_kind: Option<MandatorySeedAssetKind>,
        thumbnail_bytes: Option<Vec<u8>>,
    ) -> P2pResult<FileTicket> {
        let meta = fs::metadata(path)?;
        let file_blake3 = blake3_file_hex(path)?;
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("attachment.bin")
            .to_string();
        let entry = SeededFileEntry {
            file_blake3: file_blake3.clone(),
            path: path.to_path_buf(),
            total_size: meta.len(),
            chunk_size,
            mandatory_kind,
        };
        let ticket = FileTicket {
            file_blake3: file_blake3.clone(),
            file_name,
            total_size: meta.len(),
            chunk_size,
            seeder_peers: vec![self.identity.endpoint_id().to_string()],
            thumbnail_bytes,
        };
        ticket.validate()?;
        let mut guard = self.files.write().unwrap_or_else(|e| e.into_inner());
        guard.insert(file_blake3, entry);
        Ok(ticket)
    }

    pub fn read_chunk(&self, file_blake3: &str, chunk_index: u32) -> P2pResult<(Vec<u8>, String)> {
        let entry = {
            let guard = self.files.read().unwrap_or_else(|e| e.into_inner());
            guard
                .get(file_blake3)
                .cloned()
                .ok_or_else(|| P2pError::NotFound(format!("seeded file {file_blake3} not found")))?
        };
        read_file_chunk(&entry.path, entry.chunk_size, chunk_index)
    }

    /// Answers a [`ChunkChallengePacket`] by hashing the requested chunk from disk and signing the proof.
    pub fn answer_chunk_challenge(
        &self,
        challenge: &ChunkChallengePacket,
    ) -> P2pResult<ChunkProofPacket> {
        let (_, chunk_blake3_hash) =
            self.read_chunk(&challenge.asset_blake3_hash, challenge.chunk_index)?;
        let responder_id = self.identity.endpoint_id_hex();
        let sign_payload = chunk_proof_signing_bytes(
            &challenge.challenge_id,
            &challenge.asset_blake3_hash,
            challenge.chunk_index,
            &chunk_blake3_hash,
            &challenge.nonce,
        );
        Ok(ChunkProofPacket {
            challenge_id: challenge.challenge_id.clone(),
            asset_blake3_hash: challenge.asset_blake3_hash.clone(),
            chunk_index: challenge.chunk_index,
            chunk_blake3_hash,
            responder_id,
            signature: self.identity.sign_bytes(&sign_payload),
        })
    }

    pub fn seeding_decision(&self) -> PolicyDecision {
        let p = self.policy.read().unwrap_or_else(|e| e.into_inner()).clone();
        let pw = *self.power.read().unwrap_or_else(|e| e.into_inner());
        evaluate_seeding_permission(&p, pw)
    }
}

/// `iroh` [`ProtocolHandler`] for [`ALPN_FILES`] serving chunk downloads & `ChunkChallenge` proofs.
#[derive(Clone)]
pub struct FileTransferHandler {
    registry: FileSeedRegistry,
}

impl std::fmt::Debug for FileTransferHandler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileTransferHandler").finish_non_exhaustive()
    }
}

impl FileTransferHandler {
    pub fn new(registry: FileSeedRegistry) -> Self {
        Self { registry }
    }
}

impl ProtocolHandler for FileTransferHandler {
    fn accept(
        &self,
        connection: Connection,
    ) -> impl Future<Output = Result<(), AcceptError>> + Send {
        let registry = self.registry.clone();
        async move {
            let (mut send, mut recv) = connection.accept_bi().await?;
            let raw = recv
                .read_to_end(MAX_FILE_RPC_FRAME_BYTES)
                .await
                .map_err(AcceptError::from_err)?;
            let req: FileStreamRequest =
                postcard::from_bytes(&raw).map_err(AcceptError::from_err)?;

            let resp = match registry.seeding_decision() {
                PolicyDecision::Pause(reason) => FileStreamResponse::Error(reason.to_string()),
                PolicyDecision::Allow => match req {
                    FileStreamRequest::GetChunk {
                        file_blake3,
                        chunk_index,
                    } => match registry.read_chunk(&file_blake3, chunk_index) {
                        Ok((data, chunk_blake3)) => FileStreamResponse::ChunkData {
                            chunk_index,
                            chunk_blake3,
                            data,
                        },
                        Err(e) => FileStreamResponse::Error(e.to_string()),
                    },
                    FileStreamRequest::Challenge(ch) => match registry.answer_chunk_challenge(&ch) {
                        Ok(proof) => FileStreamResponse::Proof(proof),
                        Err(e) => FileStreamResponse::Error(e.to_string()),
                    },
                },
            };

            let out = postcard::to_allocvec(&resp).map_err(AcceptError::from_err)?;
            send.write_all(&out).await.map_err(AcceptError::from_err)?;
            let _ = send.finish();
            let _ = send.stopped().await;
            Ok(())
        }
    }
}

/// Lazily downloads a file described by [`FileTicket`] over direct `iroh` QUIC (`ALPN_FILES`),
/// resuming strictly from missing chunks in `bitmap` and verifying chunk + whole-file BLAKE3 hashes.
pub async fn download_file_with_resume(
    endpoint: &AsrxEndpoint,
    seeder: impl Into<EndpointAddr>,
    ticket: &FileTicket,
    dest_path: &Path,
    bitmap: &mut ChunkBitmap,
) -> P2pResult<u32> {
    ticket.validate()?;
    let seeder_addr: EndpointAddr = seeder.into();
    if let Some(parent) = dest_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let mut file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .open(dest_path)?;
    file.set_len(ticket.total_size)?;

    let missing = bitmap.missing_chunks();
    let mut fetched_now = 0u32;

    for chunk_index in missing {
        let req = FileStreamRequest::GetChunk {
            file_blake3: ticket.file_blake3.clone(),
            chunk_index,
        };
        let resp = send_file_rpc(endpoint, seeder_addr.clone(), &req).await?;
        match resp {
            FileStreamResponse::ChunkData {
                chunk_index: idx,
                chunk_blake3,
                data,
            } => {
                if idx != chunk_index {
                    return Err(P2pError::InvalidInput("mismatched chunk_index from seeder".into()));
                }
                if blake3_hex(&data) != chunk_blake3 {
                    return Err(P2pError::Crypto(format!(
                        "chunk {chunk_index} BLAKE3 integrity check failed"
                    )));
                }
                let offset = (chunk_index as u64) * (ticket.chunk_size as u64);
                file.seek(SeekFrom::Start(offset))?;
                file.write_all(&data)?;
                bitmap.mark_received(chunk_index);
                fetched_now = fetched_now.saturating_add(1);
            }
            FileStreamResponse::Error(msg) => {
                return Err(P2pError::NetworkUnavailable(format!(
                    "seeder refused chunk {chunk_index}: {msg}"
                )));
            }
            FileStreamResponse::Proof(_) => {
                return Err(P2pError::InvalidInput("unexpected Proof response for GetChunk".into()));
            }
        }
    }

    file.flush()?;
    drop(file);

    if bitmap.is_complete() {
        let final_hash = blake3_file_hex(dest_path)?;
        if final_hash != ticket.file_blake3 {
            return Err(P2pError::Crypto(format!(
                "downloaded file BLAKE3 mismatch: expected {}, got {final_hash}",
                ticket.file_blake3
            )));
        }
    }

    Ok(fetched_now)
}

/// Sends a [`ChunkChallengePacket`] to a remote seeder over direct `iroh` QUIC (`ALPN_FILES`).
pub async fn send_chunk_challenge_rpc(
    endpoint: &AsrxEndpoint,
    seeder: impl Into<EndpointAddr>,
    challenge: ChunkChallengePacket,
) -> P2pResult<ChunkProofPacket> {
    let resp = send_file_rpc(endpoint, seeder, &FileStreamRequest::Challenge(challenge)).await?;
    match resp {
        FileStreamResponse::Proof(proof) => Ok(proof),
        FileStreamResponse::Error(msg) => Err(P2pError::NetworkUnavailable(msg)),
        FileStreamResponse::ChunkData { .. } => {
            Err(P2pError::InvalidInput("unexpected ChunkData response for Challenge".into()))
        }
    }
}

async fn send_file_rpc(
    endpoint: &AsrxEndpoint,
    seeder: impl Into<EndpointAddr>,
    req: &FileStreamRequest,
) -> P2pResult<FileStreamResponse> {
    let raw_req =
        postcard::to_allocvec(req).map_err(|e| P2pError::Codec(format!("file rpc encode: {e}")))?;
    let conn = endpoint.connect_peer(seeder, ALPN_FILES).await?;
    let (mut send, mut recv) = conn
        .open_bi()
        .await
        .map_err(|e| P2pError::NetworkUnavailable(format!("file rpc open_bi failed: {e}")))?;
    send.write_all(&raw_req)
        .await
        .map_err(|e| P2pError::NetworkUnavailable(format!("file rpc write failed: {e}")))?;
    send.finish()
        .map_err(|e| P2pError::NetworkUnavailable(format!("file rpc finish failed: {e}")))?;

    let raw_resp = tokio::time::timeout(
        Duration::from_secs(10),
        recv.read_to_end(MAX_FILE_RPC_FRAME_BYTES),
    )
    .await
    .map_err(|_| P2pError::NetworkUnavailable("file rpc read timed out".into()))?
    .map_err(|e| P2pError::NetworkUnavailable(format!("file rpc read failed: {e}")))?;

    postcard::from_bytes(&raw_resp)
        .map_err(|e| P2pError::Codec(format!("file rpc decode: {e}")))
}

/// Reads a single chunk from disk and computes its BLAKE3 hex digest.
pub fn read_file_chunk(
    path: &Path,
    chunk_size: u32,
    chunk_index: u32,
) -> P2pResult<(Vec<u8>, String)> {
    let mut file = File::open(path)?;
    let offset = (chunk_index as u64) * (chunk_size as u64);
    file.seek(SeekFrom::Start(offset))?;
    let mut buf = vec![0u8; chunk_size as usize];
    let mut total_read = 0usize;
    while total_read < buf.len() {
        let n = file.read(&mut buf[total_read..])?;
        if n == 0 {
            break;
        }
        total_read += n;
    }
    if total_read == 0 {
        return Err(P2pError::NotFound(format!(
            "chunk {chunk_index} out of file bounds"
        )));
    }
    buf.truncate(total_read);
    let hash = blake3_hex(&buf);
    Ok((buf, hash))
}
