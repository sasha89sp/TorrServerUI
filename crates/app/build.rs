use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=../../CHANGELOG.md");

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
}

fn compile_windows_icon_resource() -> Option<PathBuf> {
    let out_dir = PathBuf::from(env::var("OUT_DIR").ok()?);
    let ico_path = out_dir.join("torrserverui.ico");
    let rc_path = out_dir.join("torrserverui.rc");
    let res_path = out_dir.join("torrserverui.res");

    let ico_bytes = build_multi_size_ico(&[16, 32, 48]);
    fs::write(&ico_path, ico_bytes).ok()?;

    let rc_content = "1 ICON \"torrserverui.ico\"\n\
         1 VERSIONINFO\n\
         FILEVERSION 1,1,0,0\n\
         PRODUCTVERSION 1,1,0,0\n\
         FILEOS 0x40004\n\
         FILETYPE 0x1\n\
         BEGIN\n\
           BLOCK \"StringFileInfo\"\n\
           BEGIN\n\
             BLOCK \"040904B0\"\n\
             BEGIN\n\
               VALUE \"CompanyName\", \"TorrServerUI\"\n\
               VALUE \"FileDescription\", \"TorrServerUI\"\n\
               VALUE \"FileVersion\", \"1.1.0.0\"\n\
               VALUE \"InternalName\", \"TorrServerUI\"\n\
               VALUE \"OriginalFilename\", \"TorrServerUI.exe\"\n\
               VALUE \"ProductName\", \"TorrServerUI\"\n\
               VALUE \"ProductVersion\", \"1.1.0\"\n\
             END\n\
           END\n\
           BLOCK \"VarFileInfo\"\n\
           BEGIN\n\
             VALUE \"Translation\", 0x0409, 1200\n\
           END\n\
         END\n";
    fs::write(&rc_path, rc_content).ok()?;

    let rc_exe = find_rc_exe()?;
    let status = Command::new(rc_exe)
        .current_dir(&out_dir)
        .args(["/nologo", "/fo"])
        .arg(&res_path)
        .arg(&rc_path)
        .status()
        .ok()?;
    if status.success() && res_path.is_file() {
        Some(res_path)
    } else {
        None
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

fn build_multi_size_ico(sizes: &[u32]) -> Vec<u8> {
    let images: Vec<(u32, Vec<u8>)> = sizes
        .iter()
        .map(|&s| (s, build_dib_icon_image(s)))
        .collect();
    let count = images.len() as u16;
    let mut out = Vec::new();
    // ICONDIR header (6 bytes)
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());

    let mut offset = 6u32 + 16u32 * (images.len() as u32);
    for (size, dib) in &images {
        let dim = if *size >= 256 { 0u8 } else { *size as u8 };
        out.push(dim);
        out.push(dim);
        out.push(0);
        out.push(0);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(dib.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += dib.len() as u32;
    }
    for (_, dib) in images {
        out.extend_from_slice(&dib);
    }
    out
}

fn build_dib_icon_image(size: u32) -> Vec<u8> {
    let s = size as f32;
    let r = (s * 0.22).max(2.0);
    let xor_bytes = (size * size * 4) as usize;
    let and_row = ((size + 31) / 32) * 4;
    let and_bytes = (and_row * size) as usize;

    let mut buf = Vec::with_capacity(40 + xor_bytes + and_bytes);
    // BITMAPINFOHEADER (40 bytes), biHeight = 2 * size for ICO XOR+AND
    buf.extend_from_slice(&40u32.to_le_bytes());
    buf.extend_from_slice(&(size as i32).to_le_bytes());
    buf.extend_from_slice(&((size * 2) as i32).to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&32u16.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&((xor_bytes + and_bytes) as u32).to_le_bytes());
    buf.extend_from_slice(&0i32.to_le_bytes());
    buf.extend_from_slice(&0i32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());

    // Bottom-up BGRA pixels
    let mut and_mask = vec![0u8; and_bytes];
    for row in 0..size {
        let y = size - 1 - row;
        let fy = y as f32 + 0.5;
        for x in 0..size {
            let fx = x as f32 + 0.5;
            let dx = (fx - s * 0.5).abs() - (s * 0.5 - r);
            let dy = (fy - s * 0.5).abs() - (s * 0.5 - r);
            let inside = if dx > 0.0 && dy > 0.0 {
                (dx * dx + dy * dy).sqrt() <= r
            } else {
                true
            };

            if !inside {
                buf.extend_from_slice(&[0, 0, 0, 0]);
                let bit_idx = (row * and_row * 8 + x) as usize;
                and_mask[bit_idx / 8] |= 1 << (7 - (bit_idx % 8));
                continue;
            }

            let in_play = fx >= s * 0.34
                && fx <= s * 0.74
                && (fy - s * 0.5).abs() <= (s * 0.74 - fx) * 0.65;
            if in_play {
                buf.extend_from_slice(&[255, 255, 255, 255]);
            } else {
                // Fluent Blue #2563EB in BGRA
                buf.extend_from_slice(&[0xEB, 0x63, 0x25, 0xFF]);
            }
        }
    }
    buf.extend_from_slice(&and_mask);
    buf
}
