fn main() {
    #[cfg(target_os = "linux")]
    {
        // `steamworks` links libsteam_api.so dynamically. Keep a copy beside the built
        // binary so $ORIGIN resolves it for dev, test and bare release runs; bundles
        // install it to /usr/lib/zeleno instead.
        println!("cargo:rerun-if-changed=vendor/steam/libsteam_api.so");
        println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN");
        println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN/..");
        println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN/../lib/zeleno");
        let manifest =
            std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));
        let source = manifest.join("vendor/steam/libsteam_api.so");
        let out = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
        // OUT_DIR lives under target/<profile>/build/...; the binary lands in target/<profile>.
        let profile_dir = out
            .ancestors()
            .find(|path| path.file_name().and_then(|name| name.to_str()) == Some("build"))
            .and_then(|path| path.parent());
        if let Some(profile_dir) = profile_dir {
            if source.exists() {
                let _ = std::fs::copy(&source, profile_dir.join("libsteam_api.so"));
            }
        }
    }
    tauri_build::build()
}
