//! Zero-dependency cross-platform microphone voice note recorder (max 60 s).
//! - Windows: native WinMM (`winmm.dll`) 16 kHz mono 16-bit PCM WAV recorder.
//! - Android: JNI bridge to `VoiceRecorderHelper` (`MediaRecorder`, AAC `.m4a`).
//! - macOS / Linux: uses system `pw-record`, `arecord`, `rec`, or `ffmpeg` if installed.
//! Falls back cleanly with an error so callers can offer the audio file picker instead.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
#[cfg(not(target_os = "android"))]
use std::time::Instant;

pub const MAX_VOICE_RECORD_SECS: u32 = 60;

fn now_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

#[derive(Debug, Clone)]
pub struct RecordedVoiceNote {
    pub path: PathBuf,
    pub duration_secs: u32,
}

#[cfg(target_os = "windows")]
mod backend {
    use super::*;
    use std::ffi::c_void;
    use std::fs::File;
    use std::io::Write;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    const WAVE_MAPPER: u32 = u32::MAX;
    const WAVE_FORMAT_PCM: u16 = 1;
    const SAMPLE_RATE: u32 = 16_000;
    const CHANNELS: u16 = 1;
    const BITS_PER_SAMPLE: u16 = 16;
    const BLOCK_ALIGN: u16 = CHANNELS * (BITS_PER_SAMPLE / 8);
    const BYTE_RATE: u32 = SAMPLE_RATE * (BLOCK_ALIGN as u32);
    const CHUNK_BYTES: usize = 6400; // 200 ms of 16 kHz mono 16-bit PCM
    const NUM_BUFFERS: usize = 4;
    const MAX_PCM_BYTES: usize = (BYTE_RATE as usize) * (MAX_VOICE_RECORD_SECS as usize);

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct WaveFormatEx {
        w_format_tag: u16,
        n_channels: u16,
        n_samples_per_sec: u32,
        n_avg_bytes_per_sec: u32,
        n_block_align: u16,
        w_bits_per_sample: u16,
        cb_size: u16,
    }

    #[repr(C)]
    struct WaveHdr {
        lp_data: *mut u8,
        dw_buffer_length: u32,
        dw_bytes_recorded: u32,
        dw_user: usize,
        dw_flags: u32,
        dw_loops: u32,
        lp_next: *mut WaveHdr,
        reserved: usize,
    }

    #[link(name = "winmm")]
    extern "system" {
        fn waveInOpen(
            phwi: *mut *mut c_void,
            u_device_id: u32,
            pwfx: *const WaveFormatEx,
            dw_callback: usize,
            dw_instance: usize,
            fdw_open: u32,
        ) -> u32;
        fn waveInPrepareHeader(hwi: *mut c_void, pwh: *mut WaveHdr, cbwh: u32) -> u32;
        fn waveInUnprepareHeader(hwi: *mut c_void, pwh: *mut WaveHdr, cbwh: u32) -> u32;
        fn waveInAddBuffer(hwi: *mut c_void, pwh: *mut WaveHdr, cbwh: u32) -> u32;
        fn waveInStart(hwi: *mut c_void) -> u32;
        fn waveInStop(hwi: *mut c_void) -> u32;
        fn waveInReset(hwi: *mut c_void) -> u32;
        fn waveInClose(hwi: *mut c_void) -> u32;
    }

    struct ActiveWinRec {
        stop_flag: Arc<AtomicBool>,
        join: std::thread::JoinHandle<Vec<u8>>,
        out_path: PathBuf,
        started_at: Instant,
    }

    static ACTIVE: OnceLock<Mutex<Option<ActiveWinRec>>> = OnceLock::new();

    fn slot() -> &'static Mutex<Option<ActiveWinRec>> {
        ACTIVE.get_or_init(|| Mutex::new(None))
    }

    fn write_wav(path: &PathBuf, pcm: &[u8]) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let mut f = File::create(path).map_err(|e| format!("Не удалось сохранить запись: {e}"))?;
        let data_len = pcm.len() as u32;
        let riff_len = 36u32.saturating_add(data_len);
        let mut hdr = Vec::with_capacity(44);
        hdr.extend_from_slice(b"RIFF");
        hdr.extend_from_slice(&riff_len.to_le_bytes());
        hdr.extend_from_slice(b"WAVEfmt ");
        hdr.extend_from_slice(&16u32.to_le_bytes());
        hdr.extend_from_slice(&WAVE_FORMAT_PCM.to_le_bytes());
        hdr.extend_from_slice(&CHANNELS.to_le_bytes());
        hdr.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
        hdr.extend_from_slice(&BYTE_RATE.to_le_bytes());
        hdr.extend_from_slice(&BLOCK_ALIGN.to_le_bytes());
        hdr.extend_from_slice(&BITS_PER_SAMPLE.to_le_bytes());
        hdr.extend_from_slice(b"data");
        hdr.extend_from_slice(&data_len.to_le_bytes());
        f.write_all(&hdr).and_then(|_| f.write_all(pcm))
            .map_err(|e| format!("Ошибка записи WAV: {e}"))
    }

    pub fn is_recording() -> bool {
        slot().lock().map(|g| g.is_some()).unwrap_or(false)
    }

    pub fn start(out_dir: &std::path::Path) -> Result<PathBuf, String> {
        if is_recording() {
            let _ = stop();
        }
        let file_name = format!("voice_{}.wav", now_ms());
        let out_path = out_dir.join(file_name);
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop_flag);
        let (init_tx, init_rx) = std::sync::mpsc::channel::<Result<(), String>>();

        let join = std::thread::Builder::new()
            .name("voice-rec-winmm".into())
            .spawn(move || {
                let mut pcm = Vec::<u8>::with_capacity(64 * 1024);
                let fmt = WaveFormatEx {
                    w_format_tag: WAVE_FORMAT_PCM,
                    n_channels: CHANNELS,
                    n_samples_per_sec: SAMPLE_RATE,
                    n_avg_bytes_per_sec: BYTE_RATE,
                    n_block_align: BLOCK_ALIGN,
                    w_bits_per_sample: BITS_PER_SAMPLE,
                    cb_size: 0,
                };
                let mut hwi: *mut c_void = std::ptr::null_mut();
                let rc = unsafe { waveInOpen(&mut hwi, WAVE_MAPPER, &fmt, 0, 0, 0) };
                if rc != 0 || hwi.is_null() {
                    let _ = init_tx.send(Err("Микрофон не найден или занят.".into()));
                    return pcm;
                }
                let hdr_sz = std::mem::size_of::<WaveHdr>() as u32;
                let mut bufs: Vec<Vec<u8>> = (0..NUM_BUFFERS).map(|_| vec![0u8; CHUNK_BYTES]).collect();
                let mut hdrs: Vec<Box<WaveHdr>> = bufs
                    .iter_mut()
                    .map(|b| {
                        Box::new(WaveHdr {
                            lp_data: b.as_mut_ptr(),
                            dw_buffer_length: CHUNK_BYTES as u32,
                            dw_bytes_recorded: 0,
                            dw_user: 0,
                            dw_flags: 0,
                            dw_loops: 0,
                            lp_next: std::ptr::null_mut(),
                            reserved: 0,
                        })
                    })
                    .collect();
                unsafe {
                    for h in &mut hdrs {
                        waveInPrepareHeader(hwi, h.as_mut(), hdr_sz);
                        waveInAddBuffer(hwi, h.as_mut(), hdr_sz);
                    }
                    if waveInStart(hwi) != 0 {
                        for h in &mut hdrs {
                            waveInUnprepareHeader(hwi, h.as_mut(), hdr_sz);
                        }
                        waveInClose(hwi);
                        let _ = init_tx.send(Err("Не удалось запустить запись с микрофона.".into()));
                        return pcm;
                    }
                }
                let _ = init_tx.send(Ok(()));

                const WHDR_DONE: u32 = 0x0000_0001;
                while !stop_bg.load(Ordering::Relaxed) && pcm.len() < MAX_PCM_BYTES {
                    let mut got_any = false;
                    for h in &mut hdrs {
                        if (h.dw_flags & WHDR_DONE) != 0 {
                            got_any = true;
                            let n = (h.dw_bytes_recorded as usize).min(CHUNK_BYTES);
                            if n > 0 && pcm.len() < MAX_PCM_BYTES {
                                let take = n.min(MAX_PCM_BYTES - pcm.len());
                                let slice = unsafe { std::slice::from_raw_parts(h.lp_data, take) };
                                pcm.extend_from_slice(slice);
                            }
                            h.dw_bytes_recorded = 0;
                            h.dw_flags &= !WHDR_DONE;
                            unsafe {
                                waveInAddBuffer(hwi, h.as_mut(), hdr_sz);
                            }
                        }
                    }
                    if !got_any {
                        std::thread::sleep(std::time::Duration::from_millis(25));
                    }
                }

                unsafe {
                    waveInStop(hwi);
                    waveInReset(hwi);
                    for h in &mut hdrs {
                        let n = (h.dw_bytes_recorded as usize).min(CHUNK_BYTES);
                        if n > 0 && pcm.len() < MAX_PCM_BYTES {
                            let take = n.min(MAX_PCM_BYTES - pcm.len());
                            let slice = std::slice::from_raw_parts(h.lp_data, take);
                            pcm.extend_from_slice(slice);
                        }
                        waveInUnprepareHeader(hwi, h.as_mut(), hdr_sz);
                    }
                    waveInClose(hwi);
                }
                pcm
            })
            .map_err(|e| format!("Поток записи не запустился: {e}"))?;

        match init_rx.recv_timeout(std::time::Duration::from_secs(3)) {
            Ok(Ok(())) => {
                if let Ok(mut g) = slot().lock() {
                    *g = Some(ActiveWinRec {
                        stop_flag,
                        join,
                        out_path: out_path.clone(),
                        started_at: Instant::now(),
                    });
                }
                Ok(out_path)
            }
            Ok(Err(e)) => {
                let _ = join.join();
                Err(e)
            }
            Err(_) => {
                stop_flag.store(true, Ordering::Relaxed);
                Err("Таймаут инициализации микрофона.".into())
            }
        }
    }

    pub fn stop() -> Result<RecordedVoiceNote, String> {
        let rec = slot()
            .lock()
            .ok()
            .and_then(|mut g| g.take())
            .ok_or_else(|| "Запись не активна.".to_string())?;
        rec.stop_flag.store(true, std::sync::atomic::Ordering::Relaxed);
        let duration_secs = rec.started_at.elapsed().as_secs().clamp(1, MAX_VOICE_RECORD_SECS as u64) as u32;
        let pcm = rec.join.join().map_err(|_| "Поток записи завершился с ошибкой.".to_string())?;
        if pcm.len() < 1600 {
            return Err("Запись слишком короткая.".into());
        }
        write_wav(&rec.out_path, &pcm)?;
        Ok(RecordedVoiceNote {
            path: rec.out_path,
            duration_secs,
        })
    }
}

#[cfg(target_os = "android")]
mod backend {
    use super::*;
    use jni::objects::JValue;

    static ACTIVE: OnceLock<Mutex<bool>> = OnceLock::new();
    fn flag() -> &'static Mutex<bool> {
        ACTIVE.get_or_init(|| Mutex::new(false))
    }

    pub fn is_recording() -> bool {
        flag().lock().map(|g| *g).unwrap_or(false)
    }

    pub fn start(out_dir: &std::path::Path) -> Result<PathBuf, String> {
        let _ = std::fs::create_dir_all(out_dir);
        let out_path = out_dir.join(format!("voice_{}.m4a", now_ms()));
        let path_s = out_path.to_string_lossy().to_string();
        let ok = crate::android_bridge::with_android_activity(|env, activity| {
            let jpath = env.new_string(&path_s).ok()?;
            let res = env
                .call_method(activity, "startVoiceRecording", "(Ljava/lang/String;)Z", &[JValue::Object(&jpath)])
                .and_then(|v| v.z())
                .ok()?;
            Some(res)
        })
        .unwrap_or(false);
        if ok {
            if let Ok(mut g) = flag().lock() {
                *g = true;
            }
            Ok(out_path)
        } else {
            Err("Предоставьте доступ к микрофону и попробуйте снова.".into())
        }
    }

    pub fn stop() -> Result<RecordedVoiceNote, String> {
        if let Ok(mut g) = flag().lock() {
            *g = false;
        }
        let raw = crate::android_bridge::with_android_activity(|env, activity| {
            let obj = env.call_method(activity, "stopVoiceRecording", "()Ljava/lang/String;", &[]).ok()?.l().ok()?;
            if obj.is_null() { return None; }
            let js = jni::objects::JString::from(obj);
            let s: String = env.get_string(&js).ok()?.into();
            Some(s)
        })
        .unwrap_or_default();
        let (secs_s, path_s) = raw.split_once('|').ok_or_else(|| "Запись не сохранена.".to_string())?;
        let path = PathBuf::from(path_s);
        if !path.is_file() {
            return Err("Файл записи не найден.".into());
        }
        let duration_secs = secs_s.parse::<u32>().unwrap_or(1).clamp(1, MAX_VOICE_RECORD_SECS);
        Ok(RecordedVoiceNote { path, duration_secs })
    }
}

#[cfg(all(unix, not(target_os = "android")))]
mod backend {
    use super::*;
    use std::process::{Child, Command, Stdio};

    struct ActiveCliRec {
        child: Child,
        out_path: PathBuf,
        started_at: Instant,
    }

    static ACTIVE: OnceLock<Mutex<Option<ActiveCliRec>>> = OnceLock::new();
    fn slot() -> &'static Mutex<Option<ActiveCliRec>> {
        ACTIVE.get_or_init(|| Mutex::new(None))
    }

    pub fn is_recording() -> bool {
        slot().lock().map(|g| g.is_some()).unwrap_or(false)
    }

    fn spawn_recorder(out_path: &PathBuf) -> Result<Child, String> {
        let p = out_path.to_string_lossy().to_string();
        let candidates: Vec<(&str, Vec<String>)> = if cfg!(target_os = "macos") {
            vec![
                ("rec", vec!["-q".into(), "-r".into(), "16000".into(), "-c".into(), "1".into(), p.clone(), "trim".into(), "0".into(), "60".into()]),
                ("ffmpeg", vec!["-y".into(), "-f".into(), "avfoundation".into(), "-i".into(), ":0".into(), "-ac".into(), "1".into(), "-ar".into(), "16000".into(), "-t".into(), "60".into(), p]),
            ]
        } else {
            vec![
                ("pw-record", vec!["--rate".into(), "16000".into(), "--channels".into(), "1".into(), p.clone()]),
                ("arecord", vec!["-q".into(), "-f".into(), "S16_LE".into(), "-r".into(), "16000".into(), "-c".into(), "1".into(), "-d".into(), "60".into(), p.clone()]),
                ("ffmpeg", vec!["-y".into(), "-f".into(), "pulse".into(), "-i".into(), "default".into(), "-ac".into(), "1".into(), "-ar".into(), "16000".into(), "-t".into(), "60".into(), p]),
            ]
        };
        for (bin, args) in candidates {
            if let Ok(child) = Command::new(bin)
                .args(&args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                return Ok(child);
            }
        }
        Err("Не найден системный рекордер микрофона (выберите готовый аудиофайл).".into())
    }

    pub fn start(out_dir: &std::path::Path) -> Result<PathBuf, String> {
        if is_recording() {
            let _ = stop();
        }
        let _ = std::fs::create_dir_all(out_dir);
        let out_path = out_dir.join(format!("voice_{}.wav", now_ms()));
        let child = spawn_recorder(&out_path)?;
        if let Ok(mut g) = slot().lock() {
            *g = Some(ActiveCliRec {
                child,
                out_path: out_path.clone(),
                started_at: Instant::now(),
            });
        }
        Ok(out_path)
    }

    pub fn stop() -> Result<RecordedVoiceNote, String> {
        let mut rec = slot()
            .lock()
            .ok()
            .and_then(|mut g| g.take())
            .ok_or_else(|| "Запись не активна.".to_string())?;
        let duration_secs = rec.started_at.elapsed().as_secs().clamp(1, MAX_VOICE_RECORD_SECS as u64) as u32;
        #[cfg(unix)]
        {
            let _ = Command::new("kill")
                .args(["-INT", &rec.child.id().to_string()])
                .status();
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        let _ = rec.child.kill();
        let _ = rec.child.wait();
        let meta = std::fs::metadata(&rec.out_path)
            .map_err(|_| "Файл записи не создан.".to_string())?;
        if meta.len() < 1600 {
            return Err("Запись слишком короткая.".into());
        }
        Ok(RecordedVoiceNote {
            path: rec.out_path,
            duration_secs,
        })
    }
}

pub fn is_voice_recording() -> bool {
    backend::is_recording()
}

pub fn start_voice_recording(out_dir: &std::path::Path) -> Result<PathBuf, String> {
    backend::start(out_dir)
}

pub fn stop_voice_recording() -> Result<RecordedVoiceNote, String> {
    backend::stop()
}
