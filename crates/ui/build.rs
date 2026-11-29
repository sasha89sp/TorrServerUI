fn main() {
    println!("cargo:rerun-if-changed=ui");
    let config = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config("ui/main.slint", config)
        .expect("Failed to compile Slint UI files");
}
