//! Two checkouts of one project on one simulator: the second command stops
//! with the choices, and `--if-busy` carries each of them out. `xcrun` and
//! `xcodebuild` are stand-ins, so nothing boots or builds. A simulator is
//! claimed on macOS only.
#![cfg(target_os = "macos")]

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use common::TempDir;
use serde_json::Value;

const PBXPROJ: &str = r#"// !$*UTF8*$!
{
	archiveVersion = 1;
	classes = {
	};
	objectVersion = 77;
	objects = {
		C1 = {isa = XCBuildConfiguration; buildSettings = {SDKROOT = iphoneos; }; name = Debug; };
		L1 = {isa = XCConfigurationList; buildConfigurations = (C1, ); defaultConfigurationIsVisible = 0; defaultConfigurationName = Debug; };
		G1 = {isa = PBXGroup; children = (); sourceTree = "<group>"; };
		P1 = {isa = PBXProject; buildConfigurationList = L1; mainGroup = G1; targets = (); };
	};
	rootObject = P1;
}
"#;

const SCHEME: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Scheme LastUpgradeVersion="1600" version="1.7">
   <BuildAction/>
   <TestAction buildConfiguration="Debug"/>
</Scheme>
"#;

/// `simctl create` adds a line to `created`, which `simctl list` reads back.
const XCRUN: &str = r#"#!/bin/sh
echo "$@" >> "$FAKE/xcrun.log"
[ "$1" = simctl ] || exit 1
case "$2" in
  list)
    printf '{"devices":{"com.apple.CoreSimulator.SimRuntime.iOS-27-0":['
    printf '{"udid":"S-USUAL","name":"iPhone 17","state":"Shutdown","isAvailable":true,"deviceTypeIdentifier":"iPhone-17"}'
    if [ -f "$FAKE/created" ]; then
      printf ',{"udid":"S-SECOND","name":"%s","state":"Shutdown","isAvailable":true,"deviceTypeIdentifier":"iPhone-17"}' "$(cat "$FAKE/created")"
    fi
    printf ']}}'
    ;;
  create) echo "$3" > "$FAKE/created"; echo S-SECOND ;;
  delete) rm -f "$FAKE/created" ;;
esac
exit 0
"#;

/// Logs its arguments, and in `app-login` runs for as long as `hold` exists.
const XCODEBUILD: &str = r#"#!/bin/sh
echo "$@" >> "$FAKE/xcodebuild.log"
case "$PWD" in
  */app-login) while [ -f "$FAKE/hold" ]; do sleep 0.1; done ;;
esac
exit 65
"#;

struct World {
    dir: TempDir,
}

impl World {
    fn new(tag: &str) -> Self {
        let dir = TempDir::new(&format!("sweetpad-sim-hold-{tag}"));
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        for (name, text) in [("xcrun", XCRUN), ("xcodebuild", XCODEBUILD)] {
            std::fs::write(bin.join(name), text).unwrap();
            std::fs::set_permissions(bin.join(name), std::fs::Permissions::from_mode(0o755))
                .unwrap();
        }
        for checkout in ["app-login", "app-search"] {
            let root = dir.join(checkout);
            let schemes = root.join("App.xcodeproj/xcshareddata/xcschemes");
            std::fs::create_dir_all(root.join(".git")).unwrap();
            std::fs::create_dir_all(&schemes).unwrap();
            std::fs::write(root.join("App.xcodeproj/project.pbxproj"), PBXPROJ).unwrap();
            std::fs::write(schemes.join("App.xcscheme"), SCHEME).unwrap();
        }
        Self { dir }
    }

    fn sweetpad(&self, checkout: &str, args: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_sweetpad"));
        let path = std::env::var("PATH").unwrap_or_default();
        cmd.args(args)
            .current_dir(self.dir.join(checkout))
            .env("PATH", format!("{}:{path}", self.dir.join("bin").display()))
            .env("FAKE", self.dir.as_os_str())
            .env("HOME", self.dir.as_os_str())
            .env("XDG_STATE_HOME", self.dir.join("state"))
            .env("XDG_CONFIG_HOME", self.dir.join("config"))
            .env_remove("SWEETPAD_IF_BUSY")
            .env_remove("SWEETPAD_ON")
            .env_remove("SWEETPAD_DESTINATION")
            .stdin(Stdio::null());
        cmd
    }

    fn test(&self, checkout: &str, extra: &[&str]) -> Output {
        let mut args = vec!["test", "--on", "iPhone 17", "-o", "json"];
        args.extend(extra);
        self.sweetpad(checkout, &args).output().unwrap()
    }

    fn log(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.join(name)).unwrap_or_default()
    }

    /// A test run of `app-login` that lasts until [`finish`](Self::finish).
    fn start_login(&self) -> Child {
        std::fs::write(self.dir.join("hold"), "").unwrap();
        let child = self
            .sweetpad("app-login", &["test", "--on", "iPhone 17"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        while !self.log("xcodebuild.log").contains("S-USUAL") {
            assert!(Instant::now() < deadline, "the first run never started");
            std::thread::sleep(Duration::from_millis(50));
        }
        child
    }

    fn finish(&self, mut child: Child) {
        std::fs::remove_file(self.dir.join("hold")).unwrap();
        child.wait().unwrap();
    }

    fn checkout(&self, name: &str) -> PathBuf {
        std::fs::canonicalize(self.dir.join(name)).unwrap()
    }
}

fn error(out: &Output) -> Value {
    let text = String::from_utf8_lossy(&out.stdout);
    let json: Value = serde_json::from_str(text.trim())
        .unwrap_or_else(|e| panic!("{e}: {text}\n{}", String::from_utf8_lossy(&out.stderr)));
    json["error"].clone()
}

fn same(path: &Value, expected: &Path) -> bool {
    path.as_str().map(Path::new) == Some(expected)
}

#[test]
fn a_second_checkout_stops_then_creates_its_own_and_keeps_it() {
    let world = World::new("create");
    let login = world.start_login();

    let stopped = world.test("app-search", &[]);
    assert_eq!(stopped.status.code(), Some(4));
    let e = error(&stopped);
    assert_eq!(e["code"], "simulator_busy", "{e}");
    assert_eq!(e["choices"], serde_json::json!(["wait", "create"]));
    assert!(same(&e["holder"]["checkout"], &world.checkout("app-login")));
    assert_eq!(
        e["commands"]["create"],
        "sweetpad test --on 'iPhone 17' -o json --if-busy create"
    );
    assert_eq!(
        world.log("xcodebuild.log").lines().count(),
        1,
        "nothing was built"
    );

    world.test("app-search", &["--if-busy", "create"]);
    assert!(world.log("xcodebuild.log").contains("id=S-SECOND"));
    assert_eq!(world.log("created").trim(), "iPhone 17 (app-search)");

    // The name means the created one in this checkout from now on, also once
    // the usual one is free.
    world.finish(login);
    world.test("app-search", &[]);
    let log = world.log("xcodebuild.log");
    assert_eq!(log.lines().count(), 3, "{log}");
    assert!(log.lines().last().unwrap().contains("id=S-SECOND"), "{log}");
    assert_eq!(log.matches("id=S-USUAL").count(), 1, "{log}");

    // Any command in another checkout deletes it once this one is gone.
    std::fs::remove_dir_all(world.dir.join("app-search")).unwrap();
    world.sweetpad("app-login", &["devices"]).output().unwrap();
    assert!(world.log("xcrun.log").contains("simctl delete S-SECOND"));
    assert!(!world.dir.join("created").exists());
}

#[test]
fn waiting_runs_on_the_usual_simulator_once_it_is_free() {
    let world = World::new("wait");
    let login = world.start_login();
    let waiting = world
        .sweetpad(
            "app-search",
            &["test", "--on", "iPhone 17", "--if-busy", "wait"],
        )
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(world.log("xcodebuild.log").lines().count(), 1);
    world.finish(login);
    let out = waiting.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("waiting up to 10 min"), "{said}");
    let log = world.log("xcodebuild.log");
    assert_eq!(log.matches("id=S-USUAL").count(), 2, "{log}");
}

#[test]
fn a_killed_command_lets_go_of_its_simulator() {
    let world = World::new("killed");
    let mut login = world.start_login();
    login.kill().unwrap();
    login.wait().unwrap();
    world.test("app-search", &[]);
    let log = world.log("xcodebuild.log");
    assert_eq!(log.matches("id=S-USUAL").count(), 2, "{log}");
    // Ends the stand-in xcodebuild the killed command left behind.
    std::fs::remove_file(world.dir.join("hold")).unwrap();
}

#[test]
fn taking_over_a_running_command_is_refused_and_a_project_can_turn_this_off() {
    let world = World::new("take");
    let login = world.start_login();
    let out = world.test("app-search", &["--if-busy", "take"]);
    let e = error(&out);
    assert_eq!(e["code"], "simulator_busy", "{e}");
    assert!(
        e["message"].as_str().unwrap().contains("is running on it"),
        "{e}"
    );

    std::fs::write(
        world.dir.join("app-search/sweetpad.toml"),
        "[simulator]\nif_busy = \"off\"\n",
    )
    .unwrap();
    world.test("app-search", &[]);
    let log = world.log("xcodebuild.log");
    assert_eq!(log.matches("id=S-USUAL").count(), 2, "{log}");
    world.finish(login);
}
