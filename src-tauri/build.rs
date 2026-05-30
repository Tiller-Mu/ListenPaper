use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=../lib/pdfium/bin/pdfium.dll");
    copy_pdfium_to_target_dir();
    tauri_build::build()
}

fn copy_pdfium_to_target_dir() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let source = manifest_dir.join("../lib/pdfium/bin/pdfium.dll");
    if !source.is_file() {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let Some(profile_dir) = out_dir
        .ancestors()
        .nth(3)
        .map(|path| path.to_path_buf())
    else {
        return;
    };

    let destination = profile_dir.join("pdfium.dll");
    fs::copy(&source, &destination).unwrap_or_else(|error| {
        panic!(
            "failed to copy {} to {}: {error}",
            source.display(),
            destination.display()
        )
    });
}
