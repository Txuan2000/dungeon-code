//! Embeds the app icon into the Windows executable. Without a resource compiler (windres /
//! llvm-rc / rc.exe) the build still succeeds, just without the icon.
fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=resources/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        if let Err(e) = embed_resource::compile("app.rc", embed_resource::NONE).manifest_optional() {
            println!("cargo:warning=app icon not embedded: {e}");
        }
    }
}
