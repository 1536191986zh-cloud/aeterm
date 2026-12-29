use std::path::PathBuf;
use std::process::Command;

/// `rust-mingw-x86_64-pc-windows-gnullvm` ships only the core CRT/kernel libs in
/// `self-contained/`, omitting a few Win32 DLL import stubs needed by `wgpu`/`winit`.
/// When building on a host with `x86_64-pc-windows-gnu` installed, stage ONLY those pure
/// import libraries into `OUT_DIR` so we never shadow gnullvm's CRT/unwind libraries.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    if std::env::var("TARGET").as_deref() != Ok("x86_64-pc-windows-gnullvm") {
        return;
    }

    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    let Ok(output) = Command::new(rustc).args(["--print", "sysroot"]).output() else {
        return;
    };
    if !output.status.success() {
        return;
    }
    let sysroot = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
    let gnu_libs = sysroot
        .join("lib")
        .join("rustlib")
        .join("x86_64-pc-windows-gnu")
        .join("lib")
        .join("self-contained");
    if !gnu_libs.is_dir() {
        return;
    }

    let Ok(out_dir) = std::env::var("OUT_DIR").map(PathBuf::from) else {
        return;
    };

    const IMPORT_STUBS: &[&str] = &[
        "libopengl32.a",
        "libshell32.a",
        "libgdi32.a",
        "libadvapi32.a",
        "libole32.a",
        "liboleaut32.a",
        "libuuid.a",
        "libcomctl32.a",
        "libcomdlg32.a",
        "libwinmm.a",
        "libbcrypt.a",
    ];

    let mut copied_any = false;
    for name in IMPORT_STUBS {
        let src = gnu_libs.join(name);
        if src.is_file() {
            let dst = out_dir.join(name);
            if std::fs::copy(&src, &dst).is_ok() {
                copied_any = true;
            }
        }
    }

    if copied_any {
        println!("cargo:rustc-link-search=native={}", out_dir.display());
    }
}
