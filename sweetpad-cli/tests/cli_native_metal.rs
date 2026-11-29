//! Swift Build may filter the environment of tool tasks. Each launcher must
//! use the release selected when the build request was created.
#![cfg(target_os = "linux")]

mod common;

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::process::Command;

#[test]
fn stand_ins_forward_native_posix_arguments_and_compiler_exit_codes() {
    let root = common::TempDir::new("standalone-metal-launchers");
    let release = root.join("release with spaces");
    let launchers = root.join("tools");
    fs::create_dir(&release).unwrap();
    fs::create_dir(&launchers).unwrap();
    let manifest = serde_json::json!({"standalone_bin": release});
    fs::write(launchers.join("installation.json"), manifest.to_string()).unwrap();
    for tool in ["metal", "metallib"] {
        let provider = release.join(tool);
        fs::write(&provider, "#!/bin/sh\nprintf '%s\\n' \"$@\"\nexit 17\n").unwrap();
        fs::set_permissions(&provider, fs::Permissions::from_mode(0o755)).unwrap();
        let launcher = launchers.join(tool);
        symlink(env!("CARGO_BIN_EXE_sweetpad"), &launcher).unwrap();
        let output = Command::new(&launcher)
            .env_clear()
            .env("SWEETPAD_METAL_TOOLS", root.join("different release"))
            .args([
                "-I/project headers",
                "-target",
                "air64-apple-macosx27.0",
                "/product with spaces/test.air",
            ])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(17));
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            "--native-only\n-I/project headers\n-target\nair64-apple-macosx27.0\n/product with spaces/test.air\n"
        );
    }
}
