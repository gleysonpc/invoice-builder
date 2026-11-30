//! Build script: on Windows, converts the app icon to `.ico` and embeds it in
//! the executable (used by Explorer, the taskbar and the title bar).

use std::env;
use std::path::PathBuf;

const ICON_PNG: &str = "assets/images/invoice.png";

fn main() {
    println!("cargo:rerun-if-changed={ICON_PNG}");
    println!("cargo:rerun-if-changed=build.rs");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_windows_icon();
    }
}

fn embed_windows_icon() {
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR is set by cargo"));
    let ico_path = out_dir.join("invoice.ico");

    let icon = image::open(ICON_PNG).unwrap_or_else(|e| panic!("reading {ICON_PNG}: {e}"));
    icon.resize(256, 256, image::imageops::FilterType::Lanczos3)
        .save_with_format(&ico_path, image::ImageFormat::Ico)
        .unwrap_or_else(|e| panic!("writing {}: {e}", ico_path.display()));

    let mut resource = winresource::WindowsResource::new();
    resource.set_icon(ico_path.to_str().expect("UTF-8 path"));
    resource
        .compile()
        .unwrap_or_else(|e| panic!("embedding the Windows icon: {e}"));
}
