fn main() {
    println!("cargo:rerun-if-changed=ui");
    let t0 = std::time::Instant::now();
    let config = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config("ui/main.slint", config)
        .expect("Failed to compile Slint UI files");
    let out_dir = std::env::var("OUT_DIR").unwrap_or_default();
    let size_mb = std::fs::read_dir(&out_dir)
        .ok()
        .and_then(|rd| {
            rd.filter_map(|e| e.ok())
                .find(|e| e.path().extension().and_then(|x| x.to_str()) == Some("rs"))
                .and_then(|e| e.metadata().ok())
        })
        .map(|m| m.len() as f64 / (1024.0 * 1024.0))
        .unwrap_or(0.0);
    println!(
        "cargo:warning=slint-build finished in {:.1}s (generated {:.1} MB)",
        t0.elapsed().as_secs_f64(),
        size_mb
    );
}
