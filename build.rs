fn main() {
    println!("cargo:rerun-if-env-changed=MPV_LIBRARY_DIR");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("linux") {
        return;
    }
    let root = std::env::var("CARGO_MANIFEST_DIR").expect("manifest directory");
    let target = std::env::var("TARGET").expect("target triple");
    let arch = target.split('-').next().expect("target architecture");
    let bundled = format!("{root}/target/mpv/{arch}/lib");
    println!("cargo:rerun-if-changed={bundled}/../build-key");
    let library = std::env::var("MPV_LIBRARY_DIR").unwrap_or(bundled);
    println!("cargo:rustc-link-search=native={library}");
    println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN/../lib/filepad:{library}");
}
