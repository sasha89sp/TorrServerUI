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
    let ico_path = out_dir.join("torrserverui.ico");
    let rc_path = out_dir.join("torrserverui.rc");
    let res_path = out_dir.join("torrserverui.res");

    let ico_bytes = build_multi_size_ico(&[16, 32, 48], true);
    fs::write(&ico_path, ico_bytes).ok()?;

    let rc_content = "1 ICON \"torrserverui.ico\"\n\
         1 VERSIONINFO\n\
         FILEVERSION 1,3,1,0\n\
         PRODUCTVERSION 1,3,1,0\n\
         FILEOS 0x40004\n\
         FILETYPE 0x1\n\
         BEGIN\n\
           BLOCK \"StringFileInfo\"\n\
           BEGIN\n\
             BLOCK \"040904B0\"\n\
             BEGIN\n\
               VALUE \"CompanyName\", \"TorrServerUI\"\n\
               VALUE \"FileDescription\", \"TorrServerUI\"\n\
               VALUE \"FileVersion\", \"1.3.1.0\"\n\
               VALUE \"InternalName\", \"TorrServerUI\"\n\
               VALUE \"OriginalFilename\", \"TorrServerUI.exe\"\n\
               VALUE \"ProductName\", \"TorrServerUI\"\n\
               VALUE \"ProductVersion\", \"1.3.1\"\n\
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

fn build_multi_size_ico(dib_sizes: &[u32], include_png_256: bool) -> Vec<u8> {
    let mut images: Vec<(u32, Vec<u8>)> = dib_sizes
        .iter()
        .map(|&s| (s, build_dib_icon_image(s)))
        .collect();
    if include_png_256 {
        images.push((256, build_png_icon_image(256)));
    }
    let count = images.len() as u16;
    let mut out = Vec::new();
    // ICONDIR header (6 bytes)
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());

    let mut offset = 6u32 + 16u32 * (images.len() as u32);
    for (size, payload) in &images {
        let dim = if *size >= 256 { 0u8 } else { *size as u8 };
        out.push(dim);
        out.push(dim);
        out.push(0);
        out.push(0);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += payload.len() as u32;
    }
    for (_, payload) in images {
        out.extend_from_slice(&payload);
    }
    out
}

fn sample_icon_rgba(x: u32, y: u32, size: u32) -> [u8; 4] {
    let s = size as f32;
    let half = s * 0.5;
    let r = (s * 0.22).max(2.0);
    let b = half - r;
    let fx = x as f32 + 0.5;
    let fy = y as f32 + 0.5;
    let qx = (fx - half).abs() - b;
    let qy = (fy - half).abs() - b;
    let sdf = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
    let cov = (0.5 - sdf).clamp(0.0, 1.0);
    if cov <= 0.0 {
        return [0, 0, 0, 0];
    }
    let alpha = (cov * 255.0).round() as u8;
    let in_play = fx >= s * 0.34
        && fx <= s * 0.74
        && (fy - half).abs() <= (s * 0.74 - fx) * 0.65;
    if in_play {
        return [255, 255, 255, alpha];
    }
    let t = (fy / s).clamp(0.0, 1.0);
    let red = (0x3B as f32 + (0x1D as f32 - 0x3B as f32) * t).round() as u8;
    let grn = (0x82 as f32 + (0x4E as f32 - 0x82 as f32) * t).round() as u8;
    let blu = (0xF6 as f32 + (0xD8 as f32 - 0xF6 as f32) * t).round() as u8;
    [red, grn, blu, alpha]
}

fn build_dib_icon_image(size: u32) -> Vec<u8> {
    let xor_bytes = (size * size * 4) as usize;
    let and_row = ((size + 31) / 32) * 4;
    let and_bytes = (and_row * size) as usize;

    let mut buf = Vec::with_capacity(40 + xor_bytes + and_bytes);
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

    let mut and_mask = vec![0u8; and_bytes];
    for row in 0..size {
        let y = size - 1 - row;
        for x in 0..size {
            let [r, g, b, a] = sample_icon_rgba(x, y, size);
            buf.extend_from_slice(&[b, g, r, a]);
            if a == 0 {
                let bit_idx = (row * and_row * 8 + x) as usize;
                and_mask[bit_idx / 8] |= 1 << (7 - (bit_idx % 8));
            }
        }
    }
    buf.extend_from_slice(&and_mask);
    buf
}

fn build_png_icon_image(size: u32) -> Vec<u8> {
    let mut raw = Vec::with_capacity((size as usize) * ((size as usize) * 4 + 1));
    for y in 0..size {
        raw.push(0); // PNG filter: None
        for x in 0..size {
            raw.extend_from_slice(&sample_icon_rgba(x, y, size));
        }
    }

    let mut zlib = Vec::with_capacity(raw.len() + 64);
    zlib.extend_from_slice(&[0x78, 0x01]);
    let chunks: Vec<&[u8]> = raw.chunks(65_535).collect();
    for (idx, chunk) in chunks.iter().enumerate() {
        let bfinal = if idx + 1 == chunks.len() { 0x01u8 } else { 0x00u8 };
        let len = chunk.len() as u16;
        zlib.push(bfinal);
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(chunk);
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut png = Vec::with_capacity(zlib.len() + 128);
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&size.to_be_bytes());
    ihdr.extend_from_slice(&size.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    push_png_chunk(&mut png, *b"IHDR", &ihdr);
    push_png_chunk(&mut png, *b"IDAT", &zlib);
    push_png_chunk(&mut png, *b"IEND", &[]);
    png
}

fn push_png_chunk(dst: &mut Vec<u8>, kind: [u8; 4], data: &[u8]) {
    dst.extend_from_slice(&(data.len() as u32).to_be_bytes());
    dst.extend_from_slice(&kind);
    dst.extend_from_slice(data);
    let mut crc = 0xFFFF_FFFFu32;
    for &b in kind.iter().chain(data.iter()) {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    dst.extend_from_slice(&(!crc).to_be_bytes());
}

fn adler32(data: &[u8]) -> u32 {
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for &b in data {
        s1 = (s1 + b as u32) % 65_521;
        s2 = (s2 + s1) % 65_521;
    }
    (s2 << 16) | s1
}
