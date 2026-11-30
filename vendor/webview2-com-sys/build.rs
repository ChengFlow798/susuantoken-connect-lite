//! Patched for susuan-connect: on the GNU target, link WebView2Loader.dll as a
//! *delay-loaded* import so the exe can start without the DLL next to it. The
//! application extracts its embedded copy and loads it before first use.
use std::{env, fs, path::PathBuf, process::Command};

const EXPORTS: &[&str] = &[
    "CompareBrowserVersions",
    "CreateCoreWebView2Environment",
    "CreateCoreWebView2EnvironmentWithOptions",
    "GetAvailableCoreWebView2BrowserVersionString",
    "GetAvailableCoreWebView2BrowserVersionStringWithOptions",
];

fn main() {
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("delay");
    fs::create_dir_all(&out).unwrap();
    let def = out.join("WebView2Loader.def");
    let mut text = String::from("LIBRARY WebView2Loader.dll\nEXPORTS\n");
    for e in EXPORTS {
        text.push_str(e);
        text.push('\n');
    }
    fs::write(&def, text).unwrap();
    // Name matches `#[link(name = "WebView2Loader.dll")]` -> libWebView2Loader.dll.a
    let lib = out.join("libWebView2Loader.dll.a");
    let dlltool = env::var("DLLTOOL").unwrap_or_else(|_| "dlltool".into());
    let status = Command::new(&dlltool)
        .arg("-d")
        .arg(&def)
        .arg("-D")
        .arg("WebView2Loader.dll")
        .arg("-m")
        .arg("i386:x86-64")
        .arg("--output-delaylib")
        .arg(&lib)
        .status()
        .expect("dlltool not found (install MinGW and add it to PATH)");
    assert!(status.success(), "dlltool failed");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=advapi32");
    println!("cargo:rerun-if-changed=build.rs");
}
