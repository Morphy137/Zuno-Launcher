//! Embeds `resources/windows/zuno.rc` (icon and version info) into the binary.

use std::path::PathBuf;

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let resources = PathBuf::from(env("CARGO_MANIFEST_DIR")).join("../../resources/windows");
    let (template, icon) = (resources.join("zuno.rc"), resources.join("zuno.ico"));
    for file in [&template, &icon] {
        println!("cargo:rerun-if-changed={}", file.display());
    }
    let version = env("CARGO_PKG_VERSION");
    let commas = ["MAJOR", "MINOR", "PATCH"].map(|part| env(&format!("CARGO_PKG_VERSION_{part}"))).join(", ");
    let rc = std::fs::read_to_string(&template)
        .expect("resources/windows/zuno.rc")
        .replace("@ICON@", &icon.display().to_string().replace('\\', "/"))
        .replace("@VERSION_COMMAS@", &commas)
        .replace("@VERSION@", &version);
    let out = PathBuf::from(env("OUT_DIR")).join("zuno.rc");
    std::fs::write(&out, rc).expect("generated zuno.rc");
    embed_resource::compile(&out, embed_resource::NONE).manifest_optional().expect("Windows resources");
}

fn env(key: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| panic!("cargo sets {key}"))
}
