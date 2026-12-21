//! Embeds the Windows icon, version info and manifest into `rustman.exe`.
//! Other targets need nothing; macOS gets its icon from the app bundle.

use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=assets/windows");
    println!("cargo:rerun-if-changed=assets/icon/rustman.ico");
    println!("cargo:rerun-if-env-changed=RUSTMAN_SKIP_WINDOWS_RESOURCES");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // scripts/check-windows.sh type-checks without a resource compiler.
    if std::env::var_os("RUSTMAN_SKIP_WINDOWS_RESOURCES").is_some() {
        println!("cargo:warning=RUSTMAN_SKIP_WINDOWS_RESOURCES set: no icon or version info");
        return;
    }
    let root = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let assets = Path::new(&root).join("assets");
    let version = env!("CARGO_PKG_VERSION");
    let mut parts: Vec<&str> = version.split(['.', '-', '+']).take(3).collect();
    parts.resize(3, "0");
    // Resource compilers want forward slashes or doubled backslashes.
    let path = |p: &Path| p.display().to_string().replace('\\', "/");
    let rc = std::fs::read_to_string(assets.join("windows/rustman.rc.in"))
        .unwrap()
        .replace("@ICON@", &path(&assets.join("icon/rustman.ico")))
        .replace(
            "@MANIFEST@",
            &path(&assets.join("windows/rustman.exe.manifest")),
        )
        .replace("@VERSION@", version)
        .replace("@VERSION_COMMA@", &format!("{},0", parts.join(",")));
    let out = Path::new(&std::env::var("OUT_DIR").unwrap()).join("rustman.rc");
    std::fs::write(&out, rc).unwrap();
    embed_resource::compile_for(&out, ["rustman"], embed_resource::NONE)
        .manifest_required()
        .expect("embedding the Windows resources (needs windres or llvm-rc)");
}
