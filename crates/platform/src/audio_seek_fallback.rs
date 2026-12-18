use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::time::Duration;

use rodio::{Decoder, OutputStreamHandle, Sink, Source};

pub(crate) struct OpenedAudioSink {
    pub sink: Sink,
    pub duration_ms: u64,
    pub seek_base_ms: u64,
}

/// Opens `path` into a `rodio::Sink`, seeking accurately to `start_pos`.
/// If Symphonia `Sink::try_seek` fails (common on FLACs without a SEEKTABLE or VBR streams),
/// falls back transparently to a fresh `Decoder` + `Source::skip_duration(pos)` and reports
/// `seek_base_ms` so elapsed position tracking remains exact.
pub(crate) fn open_sink_with_seek_fallback(
    handle: &OutputStreamHandle,
    path: &Path,
    effective_vol: f32,
    known_duration_ms: u64,
    start_pos: Option<Duration>,
    start_paused: bool,
) -> Result<OpenedAudioSink, String> {
    let file = File::open(path).map_err(|e| format!("Не удалось открыть аудиофайл: {e}"))?;
    let decoder = Decoder::new(BufReader::new(file))
        .map_err(|e| format!("Формат трека не поддерживается: {e}"))?;
    let decoder_dur_ms = decoder
        .total_duration()
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let dur_ms = if decoder_dur_ms > 0 {
        decoder_dur_ms
    } else {
        known_duration_ms
    };
    let clamped_vol = effective_vol.clamp(0.0, 1.5);

    if let Some(pos) = start_pos.filter(|p| *p > Duration::from_millis(250)) {
        let probe_sink = Sink::try_new(handle).map_err(|e| format!("Ошибка аудиовыхода: {e}"))?;
        probe_sink.pause();
        probe_sink.set_volume(clamped_vol);
        probe_sink.append(decoder);
        if probe_sink.try_seek(pos).is_ok() {
            if !start_paused {
                probe_sink.play();
            }
            return Ok(OpenedAudioSink {
                sink: probe_sink,
                duration_ms: dur_ms,
                seek_base_ms: 0,
            });
        }
        // Native `try_seek` unsupported (e.g. unindexed FLAC): drop muted probe sink and skip samples cleanly.
        probe_sink.stop();
        drop(probe_sink);

        let file2 = File::open(path).map_err(|e| format!("Не удалось открыть аудиофайл: {e}"))?;
        let decoder2 = Decoder::new(BufReader::new(file2))
            .map_err(|e| format!("Формат трека не поддерживается: {e}"))?;
        let fallback_sink =
            Sink::try_new(handle).map_err(|e| format!("Ошибка аудиовыхода: {e}"))?;
        fallback_sink.pause();
        fallback_sink.set_volume(clamped_vol);
        fallback_sink.append(decoder2.skip_duration(pos));
        if !start_paused {
            fallback_sink.play();
        }
        return Ok(OpenedAudioSink {
            sink: fallback_sink,
            duration_ms: dur_ms,
            seek_base_ms: pos.as_millis() as u64,
        });
    }

    let sink = Sink::try_new(handle).map_err(|e| format!("Ошибка аудиовыхода: {e}"))?;
    if start_paused {
        sink.pause();
    }
    sink.set_volume(clamped_vol);
    sink.append(decoder);
    if !start_paused {
        sink.play();
    }
    Ok(OpenedAudioSink {
        sink,
        duration_ms: dur_ms,
        seek_base_ms: 0,
    })
}
