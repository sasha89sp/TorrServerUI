use std::path::PathBuf;

pub fn pick_torrent_file() -> Option<PathBuf> {
    #[cfg(not(target_os = "android"))]
    {
        rfd::FileDialog::new()
            .add_filter("BitTorrent", &["torrent"])
            .pick_file()
    }
    #[cfg(target_os = "android")]
    {
        None
    }
}

pub fn pick_executable_file() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        rfd::FileDialog::new()
            .add_filter("Executable", &["exe"])
            .pick_file()
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "android")))]
    {
        rfd::FileDialog::new().pick_file()
    }
    #[cfg(target_os = "android")]
    {
        None
    }
}

pub fn pick_json_file() -> Option<PathBuf> {
    #[cfg(not(target_os = "android"))]
    {
        rfd::FileDialog::new()
            .add_filter("JSON", &["json"])
            .pick_file()
    }
    #[cfg(target_os = "android")]
    {
        None
    }
}

pub fn pick_vpn_conf_file() -> Option<PathBuf> {
    #[cfg(not(target_os = "android"))]
    {
        rfd::FileDialog::new()
            .add_filter("AmneziaWG / WireGuard", &["conf", "txt"])
            .pick_file()
    }
    #[cfg(target_os = "android")]
    {
        None
    }
}

pub fn pick_directory() -> Option<PathBuf> {
    #[cfg(not(target_os = "android"))]
    {
        rfd::FileDialog::new().pick_folder()
    }
    #[cfg(target_os = "android")]
    {
        None
    }
}

pub fn pick_any_file() -> Option<PathBuf> {
    #[cfg(not(target_os = "android"))]
    {
        rfd::FileDialog::new().pick_file()
    }
    #[cfg(target_os = "android")]
    {
        None
    }
}

pub fn pick_identity_backup_file() -> Option<PathBuf> {
    #[cfg(not(target_os = "android"))]
    {
        rfd::FileDialog::new()
            .add_filter("AsrX P2P Identity Backup", &["enc", "asrxid", "json"])
            .pick_file()
    }
    #[cfg(target_os = "android")]
    {
        None
    }
}

pub fn save_zip_file(default_name: &str) -> Option<PathBuf> {
    #[cfg(not(target_os = "android"))]
    {
        rfd::FileDialog::new()
            .set_file_name(default_name)
            .add_filter("ZIP Archive", &["zip"])
            .save_file()
    }
    #[cfg(target_os = "android")]
    {
        let _ = default_name;
        None
    }
}

pub fn save_json_file(default_name: &str) -> Option<PathBuf> {
    #[cfg(not(target_os = "android"))]
    {
        rfd::FileDialog::new()
            .set_file_name(default_name)
            .add_filter("JSON", &["json"])
            .save_file()
    }
    #[cfg(target_os = "android")]
    {
        let _ = default_name;
        None
    }
}
