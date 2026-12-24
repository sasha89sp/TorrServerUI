fn main() {
    println!("cargo:rerun-if-env-changed=ASRX_BUILD_NUMBER");
    tauri_build::build()
}
