// Build the legacy reference kernel (ref/reflib.cpp, -O2) and link it for the
// criterion benches (Rust core vs legacy FFI, SUPERVISION.md §5.4).
fn main() {
    let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir.join("../..");
    let root = repo_root.join("ref");
    let stub_dir = repo_root.join("external/adobe-sdk-stubs");
    for dep in [
        root.join("reflib.cpp"),
        root.join("legacy/Stretch.cpp"),
        root.join("legacy/Stretch.h"),
        stub_dir.clone(),
    ] {
        println!("cargo:rerun-if-changed={}", dep.display());
    }
    let out = std::env::var("OUT_DIR").unwrap();
    let obj = std::path::Path::new(&out).join("reflib.o");
    let lib = std::path::Path::new(&out).join("libstretch_ref.a");

    let status = std::process::Command::new("g++")
        .arg("-O2")
        .arg("-std=c++17")
        // Non-contracted reference contract (SUPERVISION.md: FMA contraction
        // varies by platform; the harness pins -ffp-contract=off).
        .arg("-ffp-contract=off")
        .arg("-c")
        .arg(root.join("reflib.cpp"))
        .arg("-I")
        .arg(&stub_dir)
        .arg("-pthread")
        .arg("-o")
        .arg(&obj)
        .status()
        .expect("g++ is required to build the reference harness");
    assert!(status.success(), "reflib.cpp compile failed");

    let ar_status = std::process::Command::new("ar")
        .arg("rcs")
        .arg(&lib)
        .arg(&obj)
        .status()
        .expect("ar is required to build the reference harness");
    assert!(ar_status.success(), "ar failed");

    // Explicit link directives (cc's cpp_link_stdlib variant was not applied
    // to bench/bin targets by cargo, so emit them directly).
    println!("cargo:rustc-link-search=native={}", out);
    println!("cargo:rustc-link-lib=stretch_ref");
    // macOS ships libc++ (linked as `c++`); Linux benchmark hosts use libstdc++.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-lib=c++");
    } else {
        println!("cargo:rustc-link-lib=stdc++");
    }
}
