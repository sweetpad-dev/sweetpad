use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    // N-API linker setup: `-undefined dynamic_lookup` on macOS so the cdylib
    // resolves N-API symbols from the host (node/Electron) at load time.
    napi_build::setup();

    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rustc-check-cfg=cfg(swift_source)");
    if env::var_os("CARGO_FEATURE_SWIFT_SOURCE").is_some()
        && env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos")
    {
        link_swift_source();
        // macOS has the Swift runtime at a fixed path since 10.14.4. Rust's default target for Intel is older,
        // and there the linker records an `@rpath` that nothing resolves, so the addon fails to load.
        println!("cargo::rustc-env=MACOSX_DEPLOYMENT_TARGET=11.0");
        println!("cargo::rustc-cfg=swift_source");
    }
}

/// Build the package in `swift/` and link it into the addon. SwiftSyntax ends up inside the addon; the
/// Swift runtime it needs is part of macOS, in `/usr/lib/swift`.
fn link_swift_source() {
    let package = Path::new(env!("CARGO_MANIFEST_DIR")).join("swift");
    for input in ["Package.swift", "Package.resolved", "Sources"] {
        println!("cargo::rerun-if-changed={}", package.join(input).display());
    }
    println!("cargo::rerun-if-env-changed=DEVELOPER_DIR");

    let arch = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        Ok("x86_64") => "x86_64",
        other => panic!("no Swift build for target architecture {other:?}"),
    };
    let scratch = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR")).join("swift");

    // Always optimized, a debug addon included: an unoptimized SwiftSyntax is too slow to parse on every
    // keystroke. For size rather than speed, since the library is most of what the addon weighs.
    let swift_build = || {
        let mut command = Command::new("xcrun");
        command
            .args([
                "swift",
                "build",
                "-c",
                "release",
                "--product",
                "SwiftSource",
            ])
            .args(["-Xswiftc", "-Osize", "--arch", arch])
            .arg("--only-use-versions-from-resolved-file")
            .arg("--package-path")
            .arg(&package)
            .arg("--scratch-path")
            .arg(&scratch);
        command
    };
    run(&mut swift_build());
    let products = run(swift_build().arg("--show-bin-path"));
    println!("cargo::rustc-link-search=native={products}");
    println!("cargo::rustc-link-lib=static=SwiftSource");

    // Swift objects name the runtime libraries they need, and the linker has to find them: the system's
    // through the SDK, the back-deployment shims in the toolchain.
    let sdk = run(Command::new("xcrun").args(["--sdk", "macosx", "--show-sdk-path"]));
    println!("cargo::rustc-link-search=native={sdk}/usr/lib/swift");
    let swift = PathBuf::from(run(Command::new("xcrun").args(["--find", "swift"])));
    let toolchain = swift
        .ancestors()
        .nth(2)
        .expect("swift is in the toolchain's usr/bin");
    println!(
        "cargo::rustc-link-search=native={}",
        toolchain.join("lib/swift/macosx").display()
    );
}

/// Run `command` and return what it printed, trimmed. Panics, failing the build, when it fails.
fn run(command: &mut Command) -> String {
    let output = command
        .output()
        .unwrap_or_else(|error| panic!("could not run {command:?}: {error}"));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{command:?} failed\n{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    stdout.trim().to_owned()
}
