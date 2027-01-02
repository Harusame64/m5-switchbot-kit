use std::path::PathBuf;

fn main() {
    embuild::espidf::sysenv::output();

    // Certificate the heater uses to verify AWS (or its stand-in). The file in SBL_HEATER_CA if given (root.pem of the
    // fake AWS), otherwise Amazon Root CA 1 for the real AWS
    println!("cargo:rerun-if-env-changed=SBL_HEATER_CA");
    let ca = match std::env::var("SBL_HEATER_CA") {
        Ok(path) if !path.is_empty() => PathBuf::from(path),
        _ => PathBuf::from("src/heater/amazon_root_ca1.pem"),
    };
    println!("cargo:rerun-if-changed={}", ca.display());
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let read = |p: &PathBuf| std::fs::read(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    let mut pem = read(&ca);
    // DuckDNS currently works with Amazon Root CA 1. Let's Encrypt (ISRG Root X1) is added in case that changes
    let mut ddns = pem.clone();
    if std::env::var("SBL_HEATER_CA").map_or(true, |p| p.is_empty()) {
        let isrg = PathBuf::from("src/heater/isrg_root_x1.pem");
        println!("cargo:rerun-if-changed={}", isrg.display());
        ddns.push(b'\n');
        ddns.extend(read(&isrg));
    }
    for (name, mut bytes) in [("heater_ca.pem", std::mem::take(&mut pem)), ("ddns_ca.pem", ddns)] {
        bytes.push(0); // ESP-IDF requires a trailing 0
        std::fs::write(out_dir.join(name), bytes).unwrap();
    }

    // See src/board.rs. ESP32 boards other than the ATOM Matrix
    println!("cargo:rerun-if-env-changed=SBL_BOARD");
    println!("cargo:rustc-check-cfg=cfg(devkit)");
    if std::env::var("SBL_BOARD").is_ok_and(|b| b == "devkit") {
        println!("cargo:rustc-cfg=devkit");
    }

    println!("cargo:rerun-if-changed=src/ui_web");
    println!("cargo:rerun-if-changed=src/kit");
    println!("cargo:rerun-if-changed=src/heater/page.html");
    for f in ["app.js", "page.js", "text.js"] {
        println!("cargo:rerun-if-changed=src/heater/{f}");
    }
    pages("kit", &["ui_web/led.js", "kit/base.js", "kit/server.js", "kit/app.js"], &out_dir);
    pages("heater", &["ui_web/led.js", "heater/app.js"], &out_dir);
}

/// The largest one file of a page may be when sent. While it is on its way, "turn off" has to wait
const PART_MAX: usize = 24 * 1024;

/// page.html of an app and its scripts, compressed to OUT_DIR/<app>/<name>.gz. The scripts are fetched one after the other (there are
/// few sockets) and kept by the browser. `x.js?v=@` in a later file becomes the version of x.js, so a changed script
/// is always fetched again: give a script before those that ask for it
fn pages(app: &str, scripts: &[&str], out_dir: &std::path::Path) {
    let out_dir = out_dir.join(app);
    std::fs::create_dir_all(&out_dir).unwrap();
    let mut versions = Vec::new();
    for from in scripts.iter().map(|s| format!("src/{s}")).chain([format!("src/{app}/page.html")]) {
        let name = from.rsplit('/').next().unwrap();
        let mut text = assemble(&from);
        for (script, crc) in &versions {
            text = text.replace(&format!("{script}?v=@"), &format!("{script}?v={crc:08x}"));
        }
        assert!(!text.contains("?v=@"), "{from} asks for a script that is not given before it");
        let mut crc = flate2::Crc::new();
        crc.update(text.as_bytes());
        versions.push((name.to_owned(), crc.sum()));

        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
        std::io::Write::write_all(&mut gz, text.as_bytes()).unwrap();
        let gz = gz.finish().unwrap();
        println!("{from}: {} bytes compressed", gz.len());
        assert!(gz.len() <= PART_MAX, "{from} is {} bytes compressed, more than {PART_MAX}", gz.len());
        std::fs::write(out_dir.join(format!("{name}.gz")), gz).unwrap();
    }
}

/// Puts the parts of a file together. `/*include x*/` in it stands for the file src/x
fn assemble(from: &str) -> String {
    let text = |p: &str| std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{p}: {e}")).replace("\r\n", "\n");
    let mut parts = text(from).split("/*include ").map(str::to_owned).collect::<Vec<_>>();
    for p in parts.iter_mut().skip(1) {
        let (name, rest) = p.split_once("*/").expect("/*include name*/");
        *p = text(&format!("src/{name}")) + rest;
    }
    parts.concat()
}
