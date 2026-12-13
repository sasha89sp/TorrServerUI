use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=assets/AsrX.ico");
    println!("cargo:rerun-if-changed=../../CHANGELOG.md");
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

    let rc_content = "1 ICON \"asrx.ico\"\n\
         1 VERSIONINFO\n\
         FILEVERSION 1,4,0,0\n\
         PRODUCTVERSION 1,4,0,0\n\
         FILEOS 0x40004\n\
         FILETYPE 0x1\n\
         BEGIN\n\
           BLOCK \"StringFileInfo\"\n\
           BEGIN\n\
             BLOCK \"040904B0\"\n\
             BEGIN\n\
               VALUE \"CompanyName\", \"AsrX\"\n\
               VALUE \"FileDescription\", \"AsrX\"\n\
               VALUE \"FileVersion\", \"1.4.0.0\"\n\
               VALUE \"InternalName\", \"AsrX\"\n\
               VALUE \"OriginalFilename\", \"AsrX.exe\"\n\
               VALUE \"ProductName\", \"AsrX\"\n\
               VALUE \"ProductVersion\", \"1.4.0\"\n\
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
