//! Joins the page of `installer/ui` into one HTML file and embeds `resources/windows/setup.rc`.

use std::{
    env, fs,
    path::{Path, PathBuf},
};

use serde_json::{Map, Value, json};

const GLYPHS: [&str; 15] = [
    "apps",
    "chevronLeft",
    "close",
    "layers",
    "music",
    "next",
    "pause",
    "playFilled",
    "plus",
    "previous",
    "repeat",
    "search",
    "settings",
    "shuffle",
    "volume",
];
const PRESETS: [&str; 4] = ["netflix", "spotify", "youtube", "claude"];

fn main() {
    let root = PathBuf::from(var("CARGO_MANIFEST_DIR")).join("../..");
    let out = PathBuf::from(var("OUT_DIR"));
    println!("cargo:rerun-if-env-changed=ZUNO_SETUP_PRODUCT");
    fs::write(out.join("page.html"), page(&root)).expect("generated page");
    if var("CARGO_CFG_TARGET_OS") == "windows" {
        resources(&root, &out);
    }
}

/// `/*HOST*/` stays in the page: the window fills it in when it opens.
fn page(root: &Path) -> String {
    let ui = root.join("installer/ui");
    let resources = root.join("resources");
    let glyphs = icons(&GLYPHS, |name| resources.join(format!("icons/phosphor/solar/{name}.svg")));
    let presets = icons(&PRESETS, |name| resources.join(format!("subscription-presets/{name}.svg")));
    let strings = |lang: &str| -> Value {
        serde_json::from_str(&read(&ui.join(format!("{lang}.json")))).expect("installer strings")
    };
    let data = json!({
        "glyphs": glyphs,
        "presets": presets,
        "strings": { "en": strings("en"), "es": strings("es") },
    });
    let js = format!(
        "const HOST = /*HOST*/null;\nconst DATA = {};\n{}\n{}",
        data.to_string().replace("</", "<\\/"),
        read(&ui.join("tour.js")),
        read(&ui.join("setup.js")),
    );
    let logo = sized(&read(&resources.join("brand/zuno.svg")));
    read(&ui.join("index.html"))
        .replace("/*CSS*/", &read(&ui.join("setup.css")))
        .replace("<!--LOGO-->", &logo)
        .replace("/*JS*/", &js)
}

fn icons(names: &[&str], path: impl Fn(&str) -> PathBuf) -> Map<String, Value> {
    names.iter().map(|name| ((*name).to_owned(), Value::String(sized(&read(&path(name)))))).collect()
}

/// The SVG without the size of its root element: the page gives it one.
fn sized(svg: &str) -> String {
    let start = svg.find("<svg").expect("an SVG file");
    let end = start + svg[start..].find('>').expect("an SVG root element");
    let mut root = svg[start..end].to_owned();
    for attribute in [" width=\"", " height=\""] {
        if let Some(from) = root.find(attribute) {
            let value = from + attribute.len();
            let to = value + root[value..].find('"').expect("a closed attribute") + 1;
            root.replace_range(from..to, "");
        }
    }
    root + svg[end..].trim_end()
}

fn resources(root: &Path, out: &Path) {
    let dir = root.join("resources/windows");
    let version = var("CARGO_PKG_VERSION");
    let commas = ["MAJOR", "MINOR", "PATCH"].map(|part| var(&format!("CARGO_PKG_VERSION_{part}"))).join(", ");
    let path = |name: &str| {
        let path = dir.join(name);
        println!("cargo:rerun-if-changed={}", path.display());
        path.display().to_string().replace('\\', "/")
    };
    let rc = read(&dir.join("setup.rc"))
        .replace("@ICON@", &path("zuno.ico"))
        .replace("@MANIFEST@", &path("setup.manifest"))
        .replace("@VERSION_COMMAS@", &commas)
        .replace("@VERSION@", &version);
    let file = out.join("setup.rc");
    fs::write(&file, rc).expect("generated setup.rc");
    embed_resource::compile(&file, embed_resource::NONE).manifest_required().expect("Windows resources");
}

fn read(path: &Path) -> String {
    println!("cargo:rerun-if-changed={}", path.display());
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn var(key: &str) -> String {
    env::var(key).unwrap_or_else(|_| panic!("cargo sets {key}"))
}
