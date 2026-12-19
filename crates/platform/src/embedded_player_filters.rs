//! Composable `af` (audio) and `vf` (video) filter chain builders for `libmpv`.

use torrserver_core::EQ_BAND_FREQS;

#[derive(Debug, Clone)]
pub struct AudioFilterState {
    pub eq_enabled: bool,
    pub eq_gains_db: [f32; 10],
    pub normalize: bool,
    /// 0 = normal, 1 = mono, 2 = swap L/R, 3 = stereo downmix
    pub stereo_mode: i32,
}

impl Default for AudioFilterState {
    fn default() -> Self {
        Self {
            eq_enabled: false,
            eq_gains_db: [0.0; 10],
            normalize: false,
            stereo_mode: 0,
        }
    }
}

impl AudioFilterState {
    pub fn build_mpv_af(&self) -> String {
        let mut chain: Vec<String> = Vec::new();
        if self.eq_enabled {
            for (idx, gain) in self.eq_gains_db.iter().enumerate() {
                if gain.abs() >= 0.25 {
                    let f = EQ_BAND_FREQS[idx];
                    chain.push(format!(
                        "lavfi=[equalizer=f={f}:t=q:w=1.4:g={gain:.1}]"
                    ));
                }
            }
        }
        if self.normalize {
            chain.push("lavfi=[dynaudnorm=f=150:g=15]".to_string());
        }
        match self.stereo_mode {
            1 => chain.push("lavfi=[pan=stereo|c0=0.5*c0+0.5*c1|c1=0.5*c0+0.5*c1]".to_string()),
            2 => chain.push("lavfi=[pan=stereo|c0=c1|c1=c0]".to_string()),
            3 => chain.push("lavfi=[pan=stereo|FL<FL+0.707*FC+0.707*BL|FR<FR+0.707*FC+0.707*BR]".to_string()),
            _ => {}
        }
        chain.join(",")
    }
}

#[derive(Debug, Clone, Default)]
pub struct VideoFilterState {
    pub hflip: bool,
    pub denoise: bool,
    pub sharpen: bool,
}

impl VideoFilterState {
    pub fn build_mpv_vf(&self) -> String {
        let mut chain: Vec<&str> = Vec::new();
        if self.hflip {
            chain.push("hflip");
        }
        if self.denoise {
            chain.push("hqdn3d=1.5:1.5:6:6");
        }
        if self.sharpen {
            chain.push("unsharp=5:5:0.8:5:5:0.0");
        }
        chain.join(",")
    }
}

pub fn aspect_preset_value(idx: i32) -> &'static str {
    match idx {
        1 => "16:9",
        2 => "4:3",
        3 => "21:9",
        4 => "1:1",
        _ => "-1",
    }
}
