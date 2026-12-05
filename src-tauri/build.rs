//! Reads `vendor.json` (pinned OpenRGB / PawnIO versions) and, when CI has
//! fetched the verified payloads into `vendor/`, enables `cfg(bundled_openrgb)`
//! so they are embedded into the Windows binary.

use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=vendor.json");
    println!("cargo:rerun-if-changed=vendor/openrgb-win64.zip");
    println!("cargo:rerun-if-changed=vendor/PawnIO_setup.exe");
    println!("cargo:rustc-check-cfg=cfg(bundled_openrgb)");

    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string("vendor.json").expect("vendor.json")).expect("vendor.json is valid JSON");
    let version = |key: &str| manifest[key]["version"].as_str().expect("vendor.json version").to_string();
    println!("cargo:rustc-env=UNIRGB_OPENRGB_VERSION={}", version("openrgb"));
    println!("cargo:rustc-env=UNIRGB_PAWNIO_VERSION={}", version("pawnio"));

    let windows = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    let payload = Path::new("vendor/openrgb-win64.zip").exists() && Path::new("vendor/PawnIO_setup.exe").exists();
    if windows && payload {
        println!("cargo:rustc-cfg=bundled_openrgb");
    } else if windows {
        println!("cargo:warning=vendor/ payload missing: building WITHOUT bundled OpenRGB (run scripts/fetch-vendor.ps1)");
    }

    tauri_build::build()
}
