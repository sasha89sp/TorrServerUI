use std::path::{Path, PathBuf};

/// ID used for the bundled portable MPV executable in player dropdowns and settings.
pub const BUNDLED_MPV_ID: &str = "bundled_mpv";

/// Returns the filename of the standalone portable MPV executable for the current OS.
pub fn bundled_mpv_filename() -> &'static str {
    if cfg!(target_os = "windows") {
        "mpv.exe"
    } else {
        "mpv"
    }
}

/// Searches standard locations for a bundled or user-updated standalone portable MPV executable:
/// 1. `UserData/modules/mpv/mpv(.exe)` (user override / updater)
/// 2. Next to the running executable (`mpv.exe` / `mpv`)
/// 3. macOS bundle `Contents/MacOS/mpv` and `Contents/Resources/mpv`
/// 4. Android `nativeLibraryDir/libmpv_bin.so` (if ever bundled)
pub fn find_bundled_mpv_exe_with_root(data_root: Option<&Path>) -> Option<PathBuf> {
    let fname = bundled_mpv_filename();
    if let Some(root) = data_root {
        let user_cand = root.join("modules").join("mpv").join(fname);
        if user_cand.is_file() {
            return Some(user_cand);
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let beside = dir.join(fname);
            if beside.is_file() {
                return Some(beside);
            }
            let sub = dir.join("mpv").join(fname);
            if sub.is_file() {
                return Some(sub);
            }
            #[cfg(target_os = "macos")]
            {
                if let Some(contents) = dir.parent() {
                    let res = contents.join("Resources").join(fname);
                    if res.is_file() {
                        return Some(res);
                    }
                    let res_sub = contents.join("Resources").join("mpv").join(fname);
                    if res_sub.is_file() {
                        return Some(res_sub);
                    }
                }
            }
        }
    }

    None
}

/// Convenience wrapper without an explicit `UserData` root path.
pub fn find_bundled_mpv_exe() -> Option<PathBuf> {
    find_bundled_mpv_exe_with_root(None)
}
