use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=assets/AsrX.ico");
    println!("cargo:rerun-if-changed=assets/tray.ico");
    println!("cargo:rerun-if-changed=../../CHANGELOG.md");
    println!("cargo:rerun-if-changed=../../Cargo.toml");
    println!("cargo:rerun-if-env-changed=ASRX_RC_NUMBER");
    let rc_num = env::var("ASRX_RC_NUMBER").unwrap_or_default();
    println!("cargo:rustc-env=ASRX_RC_NUMBER={}", rc_num.trim());

    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env == "msvc" {
        let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
        let manifest_path = manifest_dir.join("app.manifest");
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
            manifest_path.display()
        );
        println!("cargo:rustc-link-arg-bins=/STACK:8388608");

        if let Some(res_path) = compile_windows_icon_resource() {
            println!("cargo:rustc-link-arg-bins={}", res_path.display());
        }
    }

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "android" {
        println!("cargo:rustc-link-arg-cdylib=-Wl,-u,ANativeActivity_onCreate");
        println!("cargo:rustc-link-arg-cdylib=-Wl,-u,android_main");
        println!("cargo:rustc-link-lib=log");
        println!("cargo:rustc-link-lib=c++_shared");
    }
}

fn compile_windows_icon_resource() -> Option<PathBuf> {
    let out_dir = PathBuf::from(env::var("OUT_DIR").ok()?);
    let ico_path = out_dir.join("asrx.ico");
    let rc_path = out_dir.join("asrx.rc");
    let res_path = out_dir.join("asrx.res");

    let ico_bytes = include_bytes!("assets/AsrX.ico");
    fs::write(&ico_path, ico_bytes).ok()?;

    let pkg_ver = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "1.5.0".to_string());
    let mut parts = pkg_ver.split('.');
    let major: u16 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(1);
    let minor: u16 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(5);
    let patch: u16 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let rc_raw = env::var("ASRX_RC_NUMBER").unwrap_or_default();
    let rc_trimmed = rc_raw.trim();
    let rc_u16: u16 = rc_trimmed.parse().unwrap_or(0);
    let product_ver = if rc_trimmed.is_empty() {
        pkg_ver.clone()
    } else {
        format!("{pkg_ver}-rc-{rc_trimmed}")
    };
    let rc_content = format!(
        "1 ICON \"asrx.ico\"\n\
         1 VERSIONINFO\n\
         FILEVERSION {major},{minor},{patch},{rc_u16}\n\
         PRODUCTVERSION {major},{minor},{patch},{rc_u16}\n\
         FILEOS 0x40004\n\
         FILETYPE 0x1\n\
         BEGIN\n\
           BLOCK \"StringFileInfo\"\n\
           BEGIN\n\
             BLOCK \"040904B0\"\n\
             BEGIN\n\
               VALUE \"CompanyName\", \"AsrX\"\n\
               VALUE \"FileDescription\", \"AsrX\"\n\
               VALUE \"FileVersion\", \"{major}.{minor}.{patch}.{rc_u16}\"\n\
               VALUE \"InternalName\", \"AsrX\"\n\
               VALUE \"OriginalFilename\", \"AsrX.exe\"\n\
               VALUE \"ProductName\", \"AsrX\"\n\
               VALUE \"ProductVersion\", \"{product_ver}\"\n\
             END\n\
           END\n\
           BLOCK \"VarFileInfo\"\n\
           BEGIN\n\
             VALUE \"Translation\", 0x0409, 1200\n\
           END\n\
         END\n"
    );
    let _ = fs::write(&rc_path, rc_content);

    if let Some(rc_exe) = find_rc_exe() {
        if let Ok(status) = Command::new(rc_exe)
            .current_dir(&out_dir)
            .args(["/nologo", "/fo"])
            .arg(&res_path)
            .arg(&rc_path)
            .status()
        {
            if status.success() && res_path.is_file() {
                return Some(res_path);
            }
        }
    }

    println!(
        "cargo:warning=rc.exe unavailable or failed; using built-in Rust Win32 .res icon emitter"
    );
    write_fallback_icon_res(ico_bytes, &res_path)
}

fn write_fallback_icon_res(ico: &[u8], res_path: &Path) -> Option<PathBuf> {
    if ico.len() < 6 {
        return None;
    }
    let reserved = u16::from_le_bytes([ico[0], ico[1]]);
    let res_type = u16::from_le_bytes([ico[2], ico[3]]);
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    if reserved != 0 || res_type != 1 || count == 0 || ico.len() < 6 + count * 16 {
        return None;
    }

    let mut out = Vec::with_capacity(ico.len() + 512);
    // Mandatory 32-byte empty Win32 .res preamble header.
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&32u32.to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&[0u8; 16]);

    let mut grp = Vec::with_capacity(6 + count * 14);
    grp.extend_from_slice(&0u16.to_le_bytes());
    grp.extend_from_slice(&1u16.to_le_bytes());
    grp.extend_from_slice(&(count as u16).to_le_bytes());

    for i in 0..count {
        let entry = &ico[6 + i * 16..6 + (i + 1) * 16];
        let size = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
        let offset = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
        if size == 0 || offset.checked_add(size).map_or(true, |end| end > ico.len()) {
            return None;
        }
        let icon_id = (i + 1) as u16;
        push_win32_res_entry(&mut out, 3, icon_id, 0x1010, &ico[offset..offset + size]);
        grp.extend_from_slice(&entry[0..12]);
        grp.extend_from_slice(&icon_id.to_le_bytes());
    }

    push_win32_res_entry(&mut out, 14, 1, 0x1030, &grp);
    fs::write(res_path, out).ok()?;
    Some(res_path.to_path_buf())
}

fn push_win32_res_entry(buf: &mut Vec<u8>, res_type: u16, res_id: u16, flags: u16, data: &[u8]) {
    while buf.len() % 4 != 0 {
        buf.push(0);
    }
    buf.extend_from_slice(&(data.len() as u32).to_le_bytes());
    buf.extend_from_slice(&32u32.to_le_bytes());
    buf.extend_from_slice(&0xFFFFu16.to_le_bytes());
    buf.extend_from_slice(&res_type.to_le_bytes());
    buf.extend_from_slice(&0xFFFFu16.to_le_bytes());
    buf.extend_from_slice(&res_id.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&flags.to_le_bytes());
    buf.extend_from_slice(&0x0409u16.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(data);
    while buf.len() % 4 != 0 {
        buf.push(0);
    }
}

fn find_rc_exe() -> Option<PathBuf> {
    if Command::new("rc.exe").arg("/?").output().is_ok() {
        return Some(PathBuf::from("rc.exe"));
    }
    let kits_root = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let entries = fs::read_dir(kits_root).ok()?;
    let mut candidates: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|x| x.path().join("x64").join("rc.exe")))
        .filter(|p| p.is_file())
        .collect();
    candidates.sort();
    candidates.pop()
}
