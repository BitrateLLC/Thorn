use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-env-changed=THORN_EMBED_DIST_DIR");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let dest_path = out_dir.join("embedded_assets.rs");

    if env::var_os("CARGO_FEATURE_EMBED_FRONTEND").is_none() {
        let stub = "pub const EMBEDDED_FILES: &[(&str, &[u8], &str)] = &[];\n";
        fs::write(&dest_path, stub).expect("write embedded_assets.rs stub");
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let dist_dir = env::var("THORN_EMBED_DIST_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| manifest_dir.join("../../../dist"));
    let dist_dir = dist_dir.canonicalize().unwrap_or_else(|e| {
        panic!(
            "embed-frontend feature enabled, but frontend dist directory '{}' was not found ({e}). \
             Run `npm run build` at repository root first or set THORN_EMBED_DIST_DIR.",
            dist_dir.display()
        )
    });

    for page in ["index.html", "admin/index.html"] {
        if !dist_dir.join(page).is_file() {
            panic!(
                "embed-frontend feature enabled, but '{}/{page}' does not exist. \
                 Run `npm run build` at repository root first.",
                dist_dir.display()
            );
        }
    }

    let mut files = Vec::new();
    collect_files(&dist_dir, &dist_dir, &mut files);
    files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut out = fs::File::create(&dest_path).expect("create embedded_assets.rs");
    writeln!(out, "pub const EMBEDDED_FILES: &[(&str, &[u8], &str)] = &[").unwrap();
    for (rel_path, abs_path) in &files {
        println!("cargo:rerun-if-changed={}", abs_path.display());
        let mime = guess_mime(rel_path);
        let escaped_abs = abs_path
            .to_string_lossy()
            .replace('\\', "\\\\")
            .replace('"', "\\\"");
        writeln!(
            out,
            "    ({rel_path:?}, include_bytes!(\"{escaped_abs}\"), {mime:?}),"
        )
        .unwrap();
    }
    writeln!(out, "];").unwrap();
    println!("cargo:rerun-if-changed={}", dist_dir.display());
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let entries =
        fs::read_dir(dir).unwrap_or_else(|e| panic!("failed to read '{}': {e}", dir.display()));
    for entry in entries {
        let entry = entry.expect("read_dir entry");
        let path = entry.path();
        if path.is_dir() {
            println!("cargo:rerun-if-changed={}", path.display());
            collect_files(root, &path, out);
        } else if path.is_file() {
            let rel = path
                .strip_prefix(root)
                .expect("strip_prefix")
                .to_string_lossy()
                .replace('\\', "/");
            out.push((rel, path));
        }
    }
}

fn guess_mime(path: &str) -> &'static str {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());
    match ext.as_deref() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") | Some("mjs") => "application/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("ico") => "image/x-icon",
        Some("woff") => "font/woff",
        Some("woff2") => "font/woff2",
        Some("ttf") => "font/ttf",
        Some("wasm") => "application/wasm",
        Some("txt") | Some("map") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}
