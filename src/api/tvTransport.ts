import {
  getLegacyTvAudioMode,
  getLegacyTvEncoderMode,
  getLegacyTvRemuxMode,
  getLegacyTvVideoMode,
  parityBridge,
  type DlnaAspectMode,
  type DlnaCastResult,
  type DlnaPositionInfo,
  type DlnaVolumeInfo,
  type LegacyTvAudioMode,
  type LegacyTvEncoderMode,
  type LegacyTvRemuxMode,
  type LegacyTvVideoMode,
  type TvStreamMode,
} from './parityBridge';

export type TvProtocol = 'dlna' | 'cast';

export function isCastControlUrl(controlUrl?: string): boolean {
  return Boolean(controlUrl && controlUrl.trim().toLowerCase().startsWith('cast://'));
}

export function detectTvProtocol(controlUrl?: string, explicit?: TvProtocol): TvProtocol {
  if (explicit === 'cast' || explicit === 'dlna') return explicit;
  return isCastControlUrl(controlUrl) ? 'cast' : 'dlna';
}

function fmtTimeShort(secs: number): string {
  const s = Math.max(0, Math.floor(secs));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const r = s % 60;
  return h > 0
    ? `${h}:${String(m).padStart(2, '0')}:${String(r).padStart(2, '0')}`
    : `${String(m).padStart(2, '0')}:${String(r).padStart(2, '0')}`;
}

export const tvTransport = {
  async castMedia(
    controlUrl: string,
    mediaUrl: string,
    title: string,
    opts?: {
      posterUrl?: string;
      remuxLegacy?: boolean;
      remuxMode?: LegacyTvRemuxMode;
      videoMode?: LegacyTvVideoMode;
      audioMode?: LegacyTvAudioMode;
      encoderMode?: LegacyTvEncoderMode;
      streamMode?: TvStreamMode;
      isLegacyTv?: boolean;
      isSamsung?: boolean;
      startSecs?: number;
      protocol?: TvProtocol;
    }
  ): Promise<DlnaCastResult | null> {
    const proto = detectTvProtocol(controlUrl, opts?.protocol);
    const streamMode: TvStreamMode = opts?.streamMode ?? 'auto';
    if (proto === 'cast') {
      const res = await parityBridge.castUrlToChromecast(controlUrl, mediaUrl, title, {
        posterUrl: opts?.posterUrl,
        streamMode: streamMode === 'direct' ? 'auto' : streamMode,
        startSecs: opts?.startSecs,
        audioMode: opts?.audioMode,
        encoderMode: opts?.encoderMode,
        forceH264: opts?.videoMode === 'always',
      });
      return {
        mode: res.mode,
        remux_active: res.mode === 'hls',
        start_secs: res.start_secs,
        duration_secs: 0,
        video_transcode: res.encoder !== 'direct' && res.encoder !== 'copy',
        is_hdr: false,
        tonemapped: false,
        audio_plan: res.audio_plan,
        detail: res.detail,
        protocol: 'cast',
        hls_session_id: res.hls_session_id || undefined,
      };
    }
    if (streamMode === 'hls') {
      const hls = await parityBridge.dlnaCastHls({
        controlUrl,
        mediaUrl,
        title,
        posterUrl: opts?.posterUrl,
        seekSecs: opts?.startSecs,
        aspectMode: 'fit',
        forceH264: opts?.videoMode === 'always',
        audioMode: opts?.audioMode ?? getLegacyTvAudioMode(),
        encoderMode: opts?.encoderMode ?? getLegacyTvEncoderMode(),
        isSamsung: opts?.isSamsung ?? false,
      });
      return {
        mode: 'hls',
        remux_active: true,
        start_secs: hls.start_secs,
        duration_secs: 0,
        video_transcode: hls.encoder !== 'copy',
        is_hdr: false,
        tonemapped: false,
        audio_plan: hls.audio_plan,
        detail: `DLNA HLS · video=${hls.encoder} · audio=${hls.audio_plan}`,
        protocol: 'dlna',
        hls_session_id: hls.session_id,
      };
    }
    const isExplicitMpegts = streamMode === 'mpegts';
    const isExplicitDirect = streamMode === 'direct';
    const res = await parityBridge.castUrlToTv(controlUrl, mediaUrl, title, {
      posterUrl: opts?.posterUrl,
      remuxLegacy: isExplicitMpegts ? true : isExplicitDirect ? false : opts?.remuxLegacy,
      remuxMode: isExplicitMpegts ? 'always' : isExplicitDirect ? 'off' : (opts?.remuxMode ?? getLegacyTvRemuxMode()),
      videoMode: isExplicitDirect ? 'off' : (opts?.videoMode ?? getLegacyTvVideoMode()),
      audioMode: isExplicitDirect ? 'auto' : (opts?.audioMode ?? getLegacyTvAudioMode()),
      encoderMode: opts?.encoderMode ?? getLegacyTvEncoderMode(),
      isLegacyTv: opts?.isLegacyTv,
      isSamsung: opts?.isSamsung,
      startSecs: opts?.startSecs,
    });
    return res ? { ...res, protocol: 'dlna' } : null;
  },

  async control(controlUrl: string, action: 'play' | 'pause' | 'stop', protocol?: TvProtocol): Promise<void> {
    if (detectTvProtocol(controlUrl, protocol) === 'cast') {
      await parityBridge.castControl(controlUrl, action);
    } else {
      await parityBridge.controlTv(controlUrl, action);
    }
  },

  async getPosition(controlUrl: string, protocol?: TvProtocol): Promise<DlnaPositionInfo & { castVolume?: DlnaVolumeInfo }> {
    if (detectTvProtocol(controlUrl, protocol) === 'cast') {
      const st = await parityBridge.castGetStatus(controlUrl);
      return {
        transport_state: st.transport_state,
        rel_time_secs: st.rel_time_secs,
        duration_secs: st.duration_secs,
        rel_time_text: fmtTimeShort(st.rel_time_secs),
        duration_text: fmtTimeShort(st.duration_secs),
        track_uri: st.track_uri,
        castVolume: {
          supported: st.volume_supported,
          volume: st.volume,
          muted: st.muted,
        },
      };
    }
    return parityBridge.dlnaGetPosition(controlUrl);
  },

  async seek(controlUrl: string, targetSecs: number, protocol?: TvProtocol): Promise<void> {
    if (detectTvProtocol(controlUrl, protocol) === 'cast') {
      await parityBridge.castSeek(controlUrl, targetSecs);
    } else {
      await parityBridge.dlnaSeek(controlUrl, targetSecs);
    }
  },

  async getVolume(controlUrl: string, renderingControlUrl: string, protocol?: TvProtocol): Promise<DlnaVolumeInfo> {
    if (detectTvProtocol(controlUrl, protocol) === 'cast') {
      const st = await parityBridge.castGetStatus(controlUrl);
      return { supported: st.volume_supported, volume: st.volume, muted: st.muted };
    }
    return parityBridge.dlnaGetVolume(renderingControlUrl);
  },

  async setVolume(controlUrl: string, renderingControlUrl: string, volume: number, protocol?: TvProtocol): Promise<void> {
    if (detectTvProtocol(controlUrl, protocol) === 'cast') {
      await parityBridge.castSetVolume(controlUrl, volume);
    } else {
      await parityBridge.dlnaSetVolume(renderingControlUrl, volume);
    }
  },

  async setMute(controlUrl: string, renderingControlUrl: string, muted: boolean, protocol?: TvProtocol): Promise<void> {
    if (detectTvProtocol(controlUrl, protocol) === 'cast') {
      await parityBridge.castSetMute(controlUrl, muted);
    } else {
      await parityBridge.dlnaSetMute(renderingControlUrl, muted);
    }
  },

  async recast(opts: {
    controlUrl: string;
    mediaUrl: string;
    title: string;
    posterUrl?: string;
    seekSecs: number;
    audioIdx: number;
    audioCodec?: string;
    subIdx: number | null;
    subCodec?: string;
    aspectMode: DlnaAspectMode;
    videoH264?: boolean;
    audioMode?: LegacyTvAudioMode;
    encoderMode?: LegacyTvEncoderMode;
    isSamsung?: boolean;
    isHdr?: boolean;
    protocol?: TvProtocol;
    streamMode?: TvStreamMode;
  }): Promise<{ hlsSessionId?: string; detail?: string; mode?: 'mpegts' | 'hls' }> {
    const proto = detectTvProtocol(opts.controlUrl, opts.protocol);
    if (proto === 'cast') {
      const res = await parityBridge.castUrlToChromecast(opts.controlUrl, opts.mediaUrl, opts.title, {
        posterUrl: opts.posterUrl,
        streamMode: opts.streamMode === 'mpegts' || opts.streamMode === 'direct' ? 'auto' : (opts.streamMode ?? 'hls'),
        startSecs: opts.seekSecs,
        audioIdx: opts.audioIdx,
        audioCodec: opts.audioCodec,
        audioMode: opts.audioMode,
        encoderMode: opts.encoderMode,
        forceH264: opts.videoH264,
      });
      return {
        hlsSessionId: res.hls_session_id || undefined,
        detail: res.detail,
        mode: res.mode === 'hls' ? 'hls' : 'mpegts',
      };
    }
    if (opts.streamMode === 'hls') {
      const hls = await parityBridge.dlnaCastHls({
        controlUrl: opts.controlUrl,
        mediaUrl: opts.mediaUrl,
        title: opts.title,
        posterUrl: opts.posterUrl,
        seekSecs: opts.seekSecs,
        audioIdx: opts.audioIdx,
        audioCodec: opts.audioCodec,
        aspectMode: opts.aspectMode,
        forceH264: opts.videoH264,
        audioMode: opts.audioMode,
        encoderMode: opts.encoderMode,
        isSamsung: opts.isSamsung,
      });
      return {
        hlsSessionId: hls.session_id,
        detail: `DLNA HLS · video=${hls.encoder} · audio=${hls.audio_plan}`,
        mode: 'hls',
      };
    }
    const remuxRes = await parityBridge.dlnaRecastRemux({
      controlUrl: opts.controlUrl,
      mediaUrl: opts.mediaUrl,
      title: opts.title,
      posterUrl: opts.posterUrl,
      seekSecs: opts.seekSecs,
      audioIdx: opts.audioIdx,
      audioCodec: opts.audioCodec,
      subIdx: opts.subIdx,
      subCodec: opts.subCodec,
      aspectMode: opts.aspectMode,
      videoH264: opts.videoH264,
      audioMode: opts.audioMode,
      encoderMode: opts.encoderMode,
      isSamsung: opts.isSamsung,
      isHdr: opts.isHdr,
    });
    return {
      detail: remuxRes || `DLNA MPEG-TS · video=${opts.videoH264 ? 'h264' : 'copy'}`,
      mode: 'mpegts',
    };
  },

  async stopHls(hlsSessionId?: string): Promise<void> {
    if (hlsSessionId) {
      await parityBridge.hlsStopRemux(hlsSessionId);
    }
  },
};
