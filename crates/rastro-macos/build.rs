//! Builds rastro-mac-helper (Swift) alongside the crate on macOS, so `cargo build` is all a
//! developer needs. Elsewhere this does nothing and the adapter reports that it's unsupported.
#![allow(clippy::expect_used)]

use std::path::PathBuf;
use std::process::Command;

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("set by cargo"));
    let helper_dir = manifest_dir.join("../../platform/macos/rastro-mac-helper");
    println!(
        "cargo:rerun-if-changed={}",
        helper_dir.join("Sources").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        helper_dir.join("build.sh").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        helper_dir.join("scripts").display()
    );

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let out =
        PathBuf::from(std::env::var("OUT_DIR").expect("set by cargo")).join("rastro-mac-helper");
    let status = Command::new(helper_dir.join("build.sh"))
        .arg(&out)
        .status()
        .expect("couldn't run platform/macos/rastro-mac-helper/build.sh");
    assert!(
        status.success(),
        "building rastro-mac-helper failed ({status})"
    );
    println!("cargo:rustc-env=RASTRO_MAC_HELPER_BUILT={}", out.display());
}
