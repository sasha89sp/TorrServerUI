use std::path::PathBuf;

pub fn pick_torrent_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("BitTorrent", &["torrent"])
        .pick_file()
}

pub fn pick_executable_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Executable", &["exe"])
        .pick_file()
}

pub fn pick_json_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("JSON", &["json"])
        .pick_file()
}
