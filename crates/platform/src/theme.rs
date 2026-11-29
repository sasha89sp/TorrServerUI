#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemAppearance {
    pub is_dark: bool,
    pub accent_hex: Option<String>,
}

impl Default for SystemAppearance {
    fn default() -> Self {
        Self {
            is_dark: true,
            accent_hex: None,
        }
    }
}

pub fn parse_hex_rgb(hex: &str) -> Option<(u8, u8, u8)> {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&clean[0..2], 16).ok()?;
    let g = u8::from_str_radix(&clean[2..4], 16).ok()?;
    let b = u8::from_str_radix(&clean[4..6], 16).ok()?;
    Some((r, g, b))
}

#[cfg(target_os = "windows")]
pub fn detect_system_appearance() -> SystemAppearance {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let is_dark = hkcu
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|key| key.get_value::<u32, _>("AppsUseLightTheme"))
        .map(|val| val == 0)
        .unwrap_or(true);

    // Windows stores DWM AccentColor in ABGR DWORD order (0xAABBGGRR).
    let accent_hex = hkcu
        .open_subkey(r"Software\Microsoft\Windows\DWM")
        .and_then(|key| key.get_value::<u32, _>("AccentColor"))
        .map(|abgr| {
            let r = (abgr & 0xFF) as u8;
            let g = ((abgr >> 8) & 0xFF) as u8;
            let b = ((abgr >> 16) & 0xFF) as u8;
            format!("#{r:02X}{g:02X}{b:02X}")
        })
        .ok();

    SystemAppearance {
        is_dark,
        accent_hex,
    }
}

#[cfg(not(target_os = "windows"))]
pub fn detect_system_appearance() -> SystemAppearance {
    SystemAppearance::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_hex_rgb() {
        assert_eq!(parse_hex_rgb("#60CDFF"), Some((0x60, 0xCD, 0xFF)));
        assert_eq!(parse_hex_rgb("0067C0"), Some((0x00, 0x67, 0xC0)));
        assert_eq!(parse_hex_rgb("invalid"), None);
    }
}
