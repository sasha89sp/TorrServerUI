//! Local IMDb official dataset (`title.ratings.tsv.gz`) streaming downloader and binary lookup.
//! Streams gzip TSV into a compact sorted 5-byte-per-record binary index (`UserData/cache/imdb_ratings_v1.bin`).

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, OnceLock, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use flate2::write::GzDecoder;
use reqwest::Client;

use crate::backend::metadata_match::BROWSER_UA;

const IMDB_RATINGS_URL: &str = "https://datasets.imdbws.com/title.ratings.tsv.gz";
const MAGIC: &[u8; 5] = b"IMDB1";
const RECORD_SIZE: usize = 5;
const DATASET_TTL_SECS: u64 = 3 * 86_400;
const FAIL_COOLDOWN_SECS: i64 = 900;

static INDEX_CACHE: OnceLock<RwLock<Option<Arc<Vec<u8>>>>> = OnceLock::new();
static DOWNLOAD_MUTEX: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
static LAST_FAIL_TS: AtomicI64 = AtomicI64::new(0);

fn index_lock() -> &'static RwLock<Option<Arc<Vec<u8>>>> {
    INDEX_CACHE.get_or_init(|| RwLock::new(None))
}

fn download_lock() -> &'static tokio::sync::Mutex<()> {
    DOWNLOAD_MUTEX.get_or_init(|| tokio::sync::Mutex::new(()))
}

fn cache_file_path(userdata_dir: &Path) -> PathBuf {
    userdata_dir.join("cache").join("imdb_ratings_v1.bin")
}

fn parse_tt_num(imdb_id: &str) -> Option<u32> {
    let digits = imdb_id.trim().strip_prefix("tt")?;
    digits.parse::<u32>().ok().filter(|&n| n > 0)
}

fn is_valid_index_bytes(bytes: &[u8]) -> bool {
    bytes.len() >= MAGIC.len() + RECORD_SIZE
        && &bytes[..MAGIC.len()] == MAGIC
        && (bytes.len() - MAGIC.len()) % RECORD_SIZE == 0
}

fn is_file_fresh(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else { return false; };
    if meta.len() < (MAGIC.len() + RECORD_SIZE) as u64 {
        return false;
    }
    let Ok(modified) = meta.modified() else { return true; };
    let Ok(age) = SystemTime::now().duration_since(modified) else { return true; };
    age.as_secs() < DATASET_TTL_SECS
}

fn load_index_from_disk(path: &Path) -> Option<Arc<Vec<u8>>> {
    if !is_file_fresh(path) {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    if !is_valid_index_bytes(&bytes) {
        return None;
    }
    let arc = Arc::new(bytes);
    if let Ok(mut guard) = index_lock().write() {
        *guard = Some(arc.clone());
    }
    Some(arc)
}

fn get_cached_index(path: &Path) -> Option<Arc<Vec<u8>>> {
    if let Ok(guard) = index_lock().read() {
        if let Some(ref arc) = *guard {
            if is_valid_index_bytes(arc) {
                return Some(arc.clone());
            }
        }
    }
    load_index_from_disk(path)
}

fn binary_search_rating(bytes: &[u8], target_tt: u32) -> Option<f64> {
    if !is_valid_index_bytes(bytes) {
        return None;
    }
    let payload = &bytes[MAGIC.len()..];
    let count = payload.len() / RECORD_SIZE;
    let mut lo = 0usize;
    let mut hi = count;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let off = mid * RECORD_SIZE;
        let key = u32::from_le_bytes([
            payload[off],
            payload[off + 1],
            payload[off + 2],
            payload[off + 3],
        ]);
        if key < target_tt {
            lo = mid + 1;
        } else if key > target_tt {
            hi = mid;
        } else {
            let tenths = payload[off + 4];
            if (10..=100).contains(&tenths) {
                return Some((tenths as f64) / 10.0);
            }
            return None;
        }
    }
    None
}

struct TsvLineParser {
    tail: Vec<u8>,
    records: Vec<(u32, u8)>,
    skipped_header: bool,
}

impl TsvLineParser {
    fn new() -> Self {
        Self {
            tail: Vec::with_capacity(256),
            records: Vec::with_capacity(1_550_000),
            skipped_header: false,
        }
    }

    fn process_line(&mut self, line: &[u8]) {
        if !self.skipped_header {
            self.skipped_header = true;
            if line.starts_with(b"tconst") {
                return;
            }
        }
        let Ok(s) = std::str::from_utf8(line) else { return; };
        let mut parts = s.trim_end_matches('\r').split('\t');
        let Some(tt_str) = parts.next() else { return; };
        let Some(rate_str) = parts.next() else { return; };
        let Some(tt_num) = parse_tt_num(tt_str) else { return; };
        let Ok(rate) = rate_str.trim().parse::<f64>() else { return; };
        if (1.0..=10.0).contains(&rate) {
            let tenths = (rate * 10.0).round().clamp(10.0, 100.0) as u8;
            self.records.push((tt_num, tenths));
        }
    }

    fn finish_lines(mut self) -> Vec<(u32, u8)> {
        if !self.tail.is_empty() {
            let rem = std::mem::take(&mut self.tail);
            self.process_line(&rem);
        }
        self.records
    }
}

impl Write for TsvLineParser {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let mut start = 0usize;
        if !self.tail.is_empty() {
            if let Some(nl) = buf.iter().position(|&b| b == b'\n') {
                self.tail.extend_from_slice(&buf[..nl]);
                let line = std::mem::take(&mut self.tail);
                self.process_line(&line);
                start = nl + 1;
            } else {
                self.tail.extend_from_slice(buf);
                return Ok(buf.len());
            }
        }
        while let Some(rel) = buf[start..].iter().position(|&b| b == b'\n') {
            let end = start + rel;
            self.process_line(&buf[start..end]);
            start = end + 1;
        }
        if start < buf.len() {
            self.tail.extend_from_slice(&buf[start..]);
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

async fn download_and_build_index(
    path: &Path,
    clients: &[(String, Client)],
) -> Result<(Arc<Vec<u8>>, String), String> {
    let mut errs: Vec<String> = Vec::new();
    for (label, client) in clients {
        let resp = match client
            .get(IMDB_RATINGS_URL)
            .header("User-Agent", BROWSER_UA)
            .timeout(Duration::from_secs(45))
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                errs.push(format!("{label}:err({e})"));
                continue;
            }
        };
        if !resp.status().is_success() {
            errs.push(format!("{label}:HTTP {}", resp.status().as_u16()));
            continue;
        }

        let mut decoder = GzDecoder::new(TsvLineParser::new());
        let mut stream = resp;
        let mut stream_err: Option<String> = None;
        let mut chunks_seen = 0usize;
        loop {
            match stream.chunk().await {
                Ok(Some(chunk)) => {
                    if let Err(e) = decoder.write_all(&chunk) {
                        stream_err = Some(format!("{label}:gz({e})"));
                        break;
                    }
                    chunks_seen += 1;
                    if chunks_seen % 16 == 0 {
                        tokio::task::yield_now().await;
                    }
                }
                Ok(None) => break,
                Err(e) => {
                    stream_err = Some(format!("{label}:stream({e})"));
                    break;
                }
            }
        }
        if let Some(err) = stream_err {
            errs.push(err);
            continue;
        }
        let parser = match decoder.finish() {
            Ok(p) => p,
            Err(e) => {
                errs.push(format!("{label}:gz_end({e})"));
                continue;
            }
        };
        let mut records = parser.finish_lines();
        if records.len() < 10_000 {
            errs.push(format!("{label}:too_few({})", records.len()));
            continue;
        }
        records.sort_unstable_by_key(|(id, _)| *id);
        records.dedup_by_key(|(id, _)| *id);

        let total = records.len();
        let mut packed = Vec::with_capacity(MAGIC.len() + total * RECORD_SIZE);
        packed.extend_from_slice(MAGIC);
        for (id, tenths) in records {
            packed.extend_from_slice(&id.to_le_bytes());
            packed.push(tenths);
        }

        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let tmp = path.with_extension("bin.tmp");
        if fs::write(&tmp, &packed).is_ok() {
            let _ = fs::rename(&tmp, path);
        }
        let arc = Arc::new(packed);
        if let Ok(mut guard) = index_lock().write() {
            *guard = Some(arc.clone());
        }
        return Ok((arc, format!("dl:{}k/{label}", total / 1000)));
    }
    Err(errs.join("|"))
}

/// Looks up an IMDb rating from the local streaming-cached `title.ratings.tsv.gz` binary index.
pub async fn lookup_imdb_rating_local(
    userdata_dir: &Path,
    clients: &[(String, Client)],
    imdb_id: &str,
) -> (Option<f64>, String) {
    let Some(tt_num) = parse_tt_num(imdb_id) else {
        return (None, "imdb_tsv:bad_id".into());
    };
    let path = cache_file_path(userdata_dir);
    if let Some(idx) = get_cached_index(&path) {
        return match binary_search_rating(&idx, tt_num) {
            Some(r) => (Some(r), format!("imdb_tsv({imdb_id}):{r:.1}")),
            None => (None, format!("imdb_tsv({imdb_id}):miss")),
        };
    }

    let now_s = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let last_fail = LAST_FAIL_TS.load(Ordering::Relaxed);
    if last_fail > 0 && now_s.saturating_sub(last_fail) < FAIL_COOLDOWN_SECS {
        return (None, "imdb_tsv:cooldown".into());
    }

    let _guard = download_lock().lock().await;
    if let Some(idx) = get_cached_index(&path) {
        return match binary_search_rating(&idx, tt_num) {
            Some(r) => (Some(r), format!("imdb_tsv({imdb_id}):{r:.1}")),
            None => (None, format!("imdb_tsv({imdb_id}):miss")),
        };
    }

    match download_and_build_index(&path, clients).await {
        Ok((idx, dl_note)) => match binary_search_rating(&idx, tt_num) {
            Some(r) => (Some(r), format!("imdb_tsv({dl_note},{imdb_id}):{r:.1}")),
            None => (None, format!("imdb_tsv({dl_note},{imdb_id}):miss")),
        },
        Err(err) => {
            LAST_FAIL_TS.store(now_s, Ordering::Relaxed);
            (None, format!("imdb_tsv:fail({err})"))
        }
    }
}
