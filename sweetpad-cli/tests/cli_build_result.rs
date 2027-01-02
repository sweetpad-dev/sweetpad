//! What `sweetpad build` reports once xcodebuild exits, per output mode. A stub
//! xcodebuild replays a canned transcript, so the result is checked end to end
//! without compiling anything.

mod common;

use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Output};

use common::TempDir;
use serde_json::Value;

fn tmp(tag: &str) -> TempDir {
    let dir = TempDir::new(&format!("sweetpad-build-{tag}"));
    // Stop walk-up discovery at this directory.
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    dir
}

/// A committed project with a shared `SweetpadCIMac` scheme, so target
/// resolution settles from flags alone.
fn project() -> PathBuf {
    Path::new(env!("SWEETPAD_LIB_DIR"))
        .join("fixtures/_synthetic-objectversion-110/project/SweetpadCIApp.xcodeproj")
}

/// `sweetpad build` in `mode` against a stub xcodebuild that prints
/// `transcript` and exits with `status`.
fn build_with_stub(tag: &str, transcript: &str, status: i32, mode: &[&str]) -> Output {
    let project = project();
    let mut args = vec![
        "build",
        "--project",
        project.to_str().unwrap(),
        "--scheme",
        "SweetpadCIMac",
        "--configuration",
        "Debug",
        "--destination",
        "platform=macOS",
        "--non-interactive",
    ];
    args.extend_from_slice(mode);
    sweetpad_with_stub(tag, transcript, status, &args)
}

/// `sweetpad <args>` against a stub xcodebuild that prints `transcript` and
/// exits with `status`.
fn sweetpad_with_stub(tag: &str, transcript: &str, status: i32, args: &[&str]) -> Output {
    let (mut cmd, _home, _cwd) = stub_command(tag, transcript, status, args);
    cmd.output().expect("failed to run the sweetpad binary")
}

/// The command [`sweetpad_with_stub`] runs, the directory it uses as home and
/// state dir, and the working directory that holds the stub. Both directories
/// go when their guards drop, so a caller keeps them until the command ends.
fn stub_command(
    tag: &str,
    transcript: &str,
    status: i32,
    args: &[&str],
) -> (Command, TempDir, TempDir) {
    let home = tmp(&format!("{tag}-home"));
    let cwd = tmp(&format!("{tag}-cwd"));
    write_stub(&cwd, transcript, status);
    let cmd = command_in(&home, &cwd, args);
    (cmd, home, cwd)
}

/// Put an xcodebuild in `cwd/bin` that prints `transcript` and exits with
/// `status`, replacing the one already there. Like xcodebuild, it refuses a
/// `-project` or `-workspace` it can't find from the directory it runs in.
fn write_stub(cwd: &Path, transcript: &str, status: i32) {
    use std::os::unix::fs::PermissionsExt;

    let bin = cwd.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let log = cwd.join("transcript.log");
    std::fs::write(&log, transcript).unwrap();
    let stub = bin.join("xcodebuild");
    std::fs::write(
        &stub,
        format!(
            "#!/bin/sh\n\
             while [ $# -gt 0 ]; do\n\
             case \"$1\" in -project|-workspace) [ -e \"$2\" ] || \
             {{ echo \"xcodebuild: error: '$2' does not exist.\"; exit 66; }};; esac\n\
             shift\n\
             done\n\
             cat '{}'\nexit {status}\n",
            log.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// `sweetpad <args>` in `cwd`, with `home` as its home and state dir and the
/// stub [`write_stub`] put in `cwd` ahead of the real xcodebuild.
fn command_in(home: &Path, cwd: &Path, args: &[&str]) -> Command {
    let bin = cwd.join("bin");
    // An empty developer dir keeps the `productPath` lookup from loading the
    // installed Xcode's specs, which costs seconds and is not under test.
    let developer_dir = cwd.join("Developer");
    std::fs::create_dir_all(&developer_dir).unwrap();

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_sweetpad"));

    // These tests stub xcodebuild, which Linux hosts never run.

    cmd.env("SWEETPAD_ENGINE", "xcodebuild");
    cmd.args(args)
        .current_dir(cwd)
        .env("HOME", home)
        .env("CFFIXED_USER_HOME", home)
        .env("XDG_STATE_HOME", home)
        .env("XDG_CONFIG_HOME", home)
        .env("XDG_CACHE_HOME", home)
        .env("DEVELOPER_DIR", &developer_dir)
        .env(
            "PATH",
            format!(
                "{}:{}",
                bin.display(),
                std::env::var("PATH").unwrap_or_default()
            ),
        )
        .env_remove("NO_COLOR")
        .env_remove("FORCE_COLOR")
        .env_remove("CLICOLOR_FORCE");
    cmd
}

const WARNED: &str = "\
CompileSwift normal arm64 /src/App/ContentView.swift (in target 'SweetpadCIMac' from project 'SweetpadCIApp')
/src/App/ContentView.swift:3:9: warning: variable 'x' was never used
/src/App/ContentView.swift:4:9: warning: variable 'y' was never used
** BUILD SUCCEEDED **
";

/// `-o json` and `-o ndjson` render the same `BuildReport`, so a caller
/// switching modes gets the same fields, counts included.
#[test]
fn json_and_ndjson_report_the_same_build_result() {
    let json = build_with_stub("json", WARNED, 0, &["-o", "json"]);
    assert!(json.status.success(), "{json:?}");
    let envelope: Value = serde_json::from_slice(&json.stdout).unwrap();
    let from_json = &envelope["data"];

    let ndjson = build_with_stub("ndjson", WARNED, 0, &["-o", "ndjson"]);
    assert!(ndjson.status.success(), "{ndjson:?}");
    let stdout = String::from_utf8(ndjson.stdout).unwrap();
    let result: Value = serde_json::from_str(stdout.lines().last().unwrap()).unwrap();
    assert_eq!(result["event"], "result");
    let from_ndjson = &result["data"];

    let keys = |v: &Value| -> Vec<String> { v.as_object().unwrap().keys().cloned().collect() };
    assert_eq!(keys(from_json), keys(from_ndjson));
    for data in [from_json, from_ndjson] {
        assert!(
            data["productPath"]
                .as_str()
                .unwrap()
                .ends_with("/SweetpadCIMac.app"),
            "{data}"
        );
        assert_eq!(data["errors"], 0, "{data}");
        assert_eq!(data["warnings"], 2, "{data}");
        assert!(data["durationMs"].is_u64(), "{data}");
    }
}

#[test]
fn json_reports_the_linked_metal_library() {
    let home = tmp("metal-home");
    let cwd = tmp("metal-cwd");
    write_stub(&cwd, "** BUILD SUCCEEDED **", 0);
    let project = cwd.join("Atlas.xcodeproj");
    std::fs::create_dir(&project).unwrap();
    std::fs::write(
        project.join("project.pbxproj"),
        r#"{
            objectVersion = 77;
            objects = {
                CONFIG = { isa = XCBuildConfiguration; name = Debug; buildSettings = { SDKROOT = macosx; }; };
                LIST = { isa = XCConfigurationList; buildConfigurations = (CONFIG); defaultConfigurationName = Debug; };
                GROUP = { isa = PBXGroup; children = (); sourceTree = "<group>"; };
                SHADERS = { isa = PBXNativeTarget; name = Shaders; buildConfigurationList = LIST; productType = "com.apple.product-type.metal-library"; };
                PROJECT = { isa = PBXProject; mainGroup = GROUP; buildConfigurationList = LIST; targets = (SHADERS); };
            };
            rootObject = PROJECT;
        }"#,
    )
    .unwrap();
    let derived = cwd.join("Derived Data");
    let products = derived.join("Build/Products/Debug");
    std::fs::create_dir_all(&products).unwrap();
    let library = products.join("Night Map.metallib");
    std::fs::write(products.join("unrelated.metallib"), b"MTLB").unwrap();

    let build = || {
        let output = command_in(
            &home,
            &cwd,
            &[
                "build",
                "--json",
                "--non-interactive",
                "--project",
                project.to_str().unwrap(),
                "--scheme",
                "Shaders",
                "--configuration",
                "Debug",
                "--destination",
                "generic/platform=macOS",
                "--",
                "-derivedDataPath",
                derived.to_str().unwrap(),
                "METAL_LIBRARY_FILE_BASE=Night Map",
            ],
        )
        .output()
        .unwrap();
        assert!(output.status.success(), "{output:?}");
        serde_json::from_slice::<Value>(&output.stdout).unwrap()["data"].clone()
    };
    let missing = build();
    assert!(missing["productPath"].is_null());
    assert!(
        missing["note"]
            .as_str()
            .unwrap()
            .contains("Night Map.metallib")
    );

    std::fs::write(&library, b"MTLB").unwrap();
    let report = build();
    let path = Path::new(report["productPath"].as_str().unwrap());
    assert!(path.is_absolute());
    assert_eq!(
        path.canonicalize().unwrap(),
        library.canonicalize().unwrap()
    );
    assert!(report.get("note").is_none());
}

/// Read a failed XCTest run through the CLI, including the per-test evidence
/// that callers use to annotate CI failures.
#[test]
fn failed_test_run_matches_json_and_ndjson_results() {
    use std::os::unix::fs::PermissionsExt;

    let home = tmp("failed-tests-home");
    let cwd = tmp("failed-tests-cwd");
    let bin = cwd.join("bin");
    std::fs::create_dir(&bin).unwrap();
    let xcodebuild = bin.join("xcodebuild");
    std::fs::write(
        &xcodebuild,
        r#"#!/bin/sh
while [ "$#" -gt 1 ]; do
    if [ "$1" = -resultBundlePath ]; then mkdir -p "$2"; exit 65; fi
    shift
done
exit 1
"#,
    )
    .unwrap();
    let xcrun = bin.join("xcrun");
    std::fs::write(
        &xcrun,
        r#"#!/bin/sh
[ "$1 $2 $3 $4" = 'xcresulttool get test-results summary' ] || exit 1
echo '{"result":"Failed","totalTestCount":2,"passedTests":1,"failedTests":1,"testFailures":[{"testName":"testSum","targetName":"MathTests","failureText":"expected 4"}]}'
"#,
    ).unwrap();
    for tool in [xcodebuild, xcrun] {
        std::fs::set_permissions(tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let run = |format| {
        let out = command_in(
            &home,
            &cwd,
            &[
                "test",
                "run",
                "--project",
                project().to_str().unwrap(),
                "--scheme",
                "SweetpadCIMac",
                "--configuration",
                "Debug",
                "--destination",
                "platform=macOS",
                "-o",
                format,
            ],
        )
        .output()
        .unwrap();
        assert_eq!(out.status.code(), Some(3), "{out:?}");
        out
    };
    let json = run("json");
    let envelope: Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(envelope["ok"], false);
    assert_eq!(envelope["error"]["code"], "build_failure");
    assert_eq!(envelope["data"]["passed"], false);
    assert_eq!(envelope["data"]["passedTests"], 1);
    assert_eq!(envelope["data"]["failedTests"], 1);
    assert_eq!(envelope["data"]["failures"][0]["test"], "testSum");
    assert_eq!(envelope["data"]["failures"][0]["message"], "expected 4");
    let streamed = run("ndjson");
    let events: Vec<Value> = std::str::from_utf8(&streamed.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(events.iter().filter(|v| v["event"] == "result").count(), 1);
    let last = events.last().unwrap();
    assert_eq!(last["event"], "result");
    for field in ["ok", "error", "data"] {
        assert_eq!(last[field], envelope[field], "{field}");
    }
    let diagnostic: Value = serde_json::from_slice(&streamed.stderr).unwrap();
    assert_eq!(diagnostic["error"], envelope["error"]);
}

/// Run `sweetpad test` against an app with the Swift Testing tests `logout()`
/// and `testLogin()` and the XCTest methods `testOne` and `testTwo`, with a
/// stub `xcodebuild` that selects as Xcode 27 does: a wrong name runs nothing
/// and passes. Returns the output and every `xcodebuild` command line.
fn test_names_run(tag: &str, args: &[&str]) -> (Output, Vec<String>) {
    test_names_run_with(tag, "", "", args)
}

/// [`test_names_run`] with a `[testing]` table in `sweetpad.toml` and one in
/// the user's own config, each left out when empty.
fn test_names_run_with(
    tag: &str,
    project_testing: &str,
    user_testing: &str,
    args: &[&str],
) -> (Output, Vec<String>) {
    let (home, cwd) = test_names_stubs(tag, project_testing, user_testing);
    let project = project();
    let mut full = build_args(&project);
    full[0] = "test";
    full.extend(args);
    let out = command_in(&home, &cwd, &full).output().unwrap();
    let calls = std::fs::read_to_string(cwd.join("calls.txt")).unwrap_or_default();
    (out, calls.lines().map(str::to_string).collect())
}

/// The home and working directory of a [`test_names_run_with`].
fn test_names_stubs(tag: &str, project_testing: &str, user_testing: &str) -> (TempDir, TempDir) {
    use std::os::unix::fs::PermissionsExt;

    let home = tmp(&format!("{tag}-home"));
    let cwd = tmp(&format!("{tag}-cwd"));
    if !project_testing.is_empty() {
        let text = format!(
            "project = {:?}\n[testing]\n{project_testing}\n",
            project().display().to_string()
        );
        std::fs::write(cwd.join("sweetpad.toml"), text).unwrap();
    }
    if !user_testing.is_empty() {
        std::fs::create_dir(home.join("sweetpad")).unwrap();
        let text = format!("[defaults.testing]\n{user_testing}\n");
        std::fs::write(home.join("sweetpad/config.toml"), text).unwrap();
    }
    let bin = cwd.join("bin");
    std::fs::create_dir(&bin).unwrap();
    let calls = cwd.join("calls.txt");
    std::fs::write(
        bin.join("xcodebuild"),
        r#"#!/bin/sh
case "$*" in *-only-testing* | *-enumerate-tests*) echo "$*" >> "CALLS" ;; esac
bundle= list= ran= skipped=' '
while [ "$#" -gt 0 ]; do
    case "$1" in
    -resultBundlePath) bundle=$2; shift ;;
    -test-enumeration-output-path) list=$2; shift ;;
    '-only-testing:AppTests/S/logout()') ran="$ran logout" ;;
    '-only-testing:AppTests/S/testLogin()') ran="$ran login" ;;
    -only-testing:AppTests/L/testOne | '-only-testing:AppTests/L/testOne()') ran="$ran one" ;;
    -only-testing:AppTests/L/testTwo | '-only-testing:AppTests/L/testTwo()') ran="$ran two" ;;
    -skip-testing:AppTests/L/testTwo) skipped=' two ' ;;
    esac
    shift
done
selected=' '
for t in $ran; do
    case "$skipped" in *" $t "*) ;; *) selected="$selected$t " ;; esac
done
echo '/src/App/App.swift:3:1: warning: unused'
if [ -n "$list" ]; then
    on= off=
    for t in logout:S/logout login:S/testLogin one:L/testOne two:L/testTwo; do
        entry="{\"identifier\":\"AppTests/${t#*:}()\"}"
        case "$selected" in
        *" ${t%%:*} "*) on="$on${on:+,}$entry" ;;
        *) off="$off${off:+,}$entry" ;;
        esac
    done
    echo "{\"errors\":[],\"values\":[{\"enabledTests\":[$on],\"disabledTests\":[$off]}]}" > "$list"
elif [ -n "$bundle" ]; then
    mkdir -p "$bundle" && echo "$selected" > "$bundle/ran"
fi
echo '** TEST SUCCEEDED **'
"#
        .replace("CALLS", calls.to_str().unwrap()),
    )
    .unwrap();
    std::fs::write(
        bin.join("xcrun"),
        r#"#!/bin/sh
for last; do :; done
ran=$(cat "$last/ran") || exit 1
case "$1 $2 $3 $4" in
'xcresulttool get test-results summary')
    set -- $ran
    echo "{\"result\":\"Passed\",\"totalTestCount\":$#,\"passedTests\":$#}" ;;
'xcresulttool get test-results tests')
    sep= cases=
    for t in $ran; do
        case $t in
        logout) id='S/logout()' url='S/logout()' ;;
        login) id='S/testLogin()' url='S/testLogin()' ;;
        one) id='L/testOne()' url='L/testOne' ;;
        two) id='L/testTwo()' url='L/testTwo' ;;
        esac
        cases="$cases$sep{\"nodeType\":\"Test Case\",\"nodeIdentifier\":\"$id\",\"nodeIdentifierURL\":\"test://com.apple.xcode/App/AppTests/$url\",\"result\":\"Passed\"}"
        sep=,
    done
    echo "{\"testNodes\":[{\"nodeType\":\"Unit test bundle\",\"name\":\"AppTests\",\"children\":[$cases]}]}" ;;
*) exit 1 ;;
esac
"#,
    )
    .unwrap();
    for tool in ["xcodebuild", "xcrun"] {
        std::fs::set_permissions(bin.join(tool), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    (home, cwd)
}

#[test]
fn a_name_missing_its_parentheses_runs_and_is_corrected() {
    let (out, calls) = test_names_run(
        "names-fixed",
        &["--only-testing", "AppTests/S/logout", "-o", "json"],
    );
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let envelope: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(envelope["data"]["passedTests"], 1);
    assert_eq!(
        envelope["data"]["correctedNames"][0]["correct"],
        "AppTests/S/logout()"
    );
    // Nothing was wrong enough to ask for the scheme's tests.
    assert_eq!(calls.len(), 1, "{calls:?}");
}

#[test]
fn a_wrong_name_beside_a_right_one_warns_last_and_fails_only_when_strict() {
    let names = [
        "--only-testing",
        "AppTests/L/testOne",
        "--only-testing",
        "AppTests/S/logot",
    ];
    let (out, _) = test_names_run("names-warn", &names);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.ends_with(&format!("{UNMATCHED}{NAMES_TIP}")),
        "{stderr}"
    );

    let mut strict = names.to_vec();
    strict.extend(["--strict-names", "-o", "json"]);
    let (out, _) = test_names_run("names-strict", &strict);
    assert_eq!(out.status.code(), Some(3), "{out:?}");
    let envelope: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(envelope["ok"], false);
    assert_eq!(envelope["data"]["passedTests"], 1);
    assert_eq!(
        envelope["data"]["unmatchedNames"][0]["suggestion"],
        "AppTests/S/logout()"
    );
}

const UNMATCHED: &str =
    "warning: 'AppTests/S/logot' matched no test; did you mean 'AppTests/S/logout()'?\n";
const CORRECTED: &str =
    "warning: 'AppTests/S/logout' ran as 'AppTests/S/logout()'; use that name next time\n";
const NAMES_TIP: &str =
    "tip: to make this an error, set strict_names = true under [testing] in sweetpad.toml\n";
const PARENTHESES_TIP: &str = "tip: to make a missing '()' an error, set strict_parentheses = \
                               true under [testing] in sweetpad.toml\n";

/// Each setting fails its own kind of name. A tip suggests only what is not
/// set, and only on a run that passed.
#[test]
fn the_strict_settings_fail_the_run_and_end_their_own_tip() {
    let both = [
        "--only-testing",
        "AppTests/S/logout",
        "--only-testing",
        "AppTests/S/logot",
    ];
    let warnings = format!("{CORRECTED}{UNMATCHED}");
    for (tag, project, user, flags, code, end) in [
        (
            "none",
            "",
            "",
            &[][..],
            0,
            format!("{warnings}{NAMES_TIP}{PARENTHESES_TIP}"),
        ),
        // The tips keep the warnings company on stderr.
        (
            "json",
            "",
            "",
            &["-o", "json"],
            0,
            format!("{warnings}{NAMES_TIP}{PARENTHESES_TIP}"),
        ),
        (
            "names",
            "strict_names = true",
            "",
            &[],
            3,
            format!("{warnings}error: 1 '--only-testing' name matched no test\n"),
        ),
        (
            "parentheses",
            "strict_parentheses = true",
            "",
            &[],
            3,
            format!("{warnings}error: 1 '--only-testing' name was missing its parentheses\n"),
        ),
        (
            "both",
            "strict_names = true\nstrict_parentheses = true",
            "",
            &[],
            3,
            format!(
                "{warnings}error: 1 '--only-testing' name matched no test, and 1 was missing \
                 its parentheses\n"
            ),
        ),
        (
            "off-once",
            "strict_names = true\nstrict_parentheses = true",
            "",
            &["--no-strict-names"],
            0,
            warnings.clone(),
        ),
        (
            "set-off",
            "strict_names = false",
            "",
            &[],
            0,
            format!("{warnings}{PARENTHESES_TIP}"),
        ),
        // The user's own config beats the committed file.
        (
            "user",
            "strict_names = true",
            "strict_names = false\nstrict_parentheses = false",
            &[],
            0,
            warnings.clone(),
        ),
    ] {
        let mut args = both.to_vec();
        args.extend(flags);
        let (out, _) = test_names_run_with(&format!("strict-{tag}"), project, user, &args);
        assert_eq!(out.status.code(), Some(code), "{tag}: {out:?}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.ends_with(&end), "{tag}: {stderr}");
        if flags.contains(&"json") {
            serde_json::from_slice::<Value>(&out.stdout).unwrap();
        }
    }

    let (out, _) = test_names_run("strict-conflict", &["--strict-names", "--no-strict-names"]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
}

#[test]
fn a_run_of_only_wrong_names_says_which_test_was_meant() {
    let (out, _) = test_names_run("names-none", &["--only-testing", "AppTests/L/testOnee"]);
    assert_eq!(out.status.code(), Some(3), "{out:?}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("no tests ran"), "{stderr}");
    assert!(
        stderr.contains("did you mean 'AppTests/L/testOne()'?"),
        "{stderr}"
    );
}

#[test]
fn a_run_of_no_tests_still_reports_the_names_as_data() {
    for (tag, extra) in [("after", &[][..]), ("before", &["--check-names"])] {
        let mut args = vec!["--only-testing", "AppTests/S/logot", "-o", "json"];
        args.extend(extra);
        let (out, _) = test_names_run(&format!("names-data-{tag}"), &args);
        assert_eq!(out.status.code(), Some(3), "{tag}: {out:?}");
        let envelope: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(envelope["ok"], false, "{tag}");
        let data = &envelope["data"];
        assert_eq!(data["passed"], false, "{tag}");
        assert_eq!(data["total"], 0, "{tag}");
        assert_eq!(
            data["unmatchedNames"][0]["suggestion"], "AppTests/S/logout()",
            "{tag}"
        );
    }
}

#[test]
fn a_right_name_whose_test_was_skipped_is_not_called_misspelled() {
    const SKIP: [&str; 2] = ["--skip-testing", "AppTests/L/testTwo"];
    for (spelling, skip) in [
        ("AppTests/L/testTwo", &SKIP[..]),
        ("AppTests/L/testTwo()", &SKIP),
        ("AppTests/L/testTwo", &["--check-names", SKIP[0], SKIP[1]]),
        (
            "AppTests/L/testTwo",
            &["--", "-skip-testing:AppTests/L/testTwo"],
        ),
    ] {
        let mut args = vec![
            "--only-testing",
            "AppTests/L/testOne",
            "--only-testing",
            spelling,
        ];
        args.extend(skip);
        let (out, _) = test_names_run("names-skipped", &args);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {out:?}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains(&format!("'{spelling}' ran no test: it exists")),
            "{args:?}: {stderr}"
        );
        assert!(!stderr.contains("did you mean"), "{args:?}: {stderr}");
    }
}

#[test]
fn a_swift_test_named_like_an_xctest_method_gets_its_full_name() {
    let names = [
        "--only-testing",
        "AppTests/L/testOne",
        "--only-testing",
        "AppTests/S/testLogin",
    ];
    let (out, _) = test_names_run("names-login", &names);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("did you mean 'AppTests/S/testLogin()'?"),
        "{stderr}"
    );
}

#[test]
fn checking_names_first_records_the_build_it_made() {
    let (home, cwd) = test_names_stubs("names-record", "", "");
    let project = project();
    let read = || {
        let args = [
            "build",
            "diagnostics",
            "--project",
            project.to_str().unwrap(),
            "-o",
            "json",
        ];
        let out = command_in(&home, &cwd, &args).output().unwrap();
        let record: Value = serde_json::from_slice(&out.stdout).unwrap();
        record["data"].clone()
    };
    for (name, code) in [("AppTests/S/logot", 3), ("AppTests/S/logout", 0)] {
        // The record of a build that failed before this one.
        let stub = std::fs::read_to_string(cwd.join("bin/xcodebuild")).unwrap();
        write_stub(&cwd, BROKEN, 65);
        let out = command_in(&home, &cwd, &build_args(&project))
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(3), "{out:?}");
        assert_eq!(read()["ok"], false);
        std::fs::write(cwd.join("bin/xcodebuild"), stub).unwrap();

        let mut args = build_args(&project);
        args[0] = "test";
        args.extend(["--check-names", "--only-testing", name]);
        let out = command_in(&home, &cwd, &args).output().unwrap();
        assert_eq!(out.status.code(), Some(code), "{name}: {out:?}");
        let record = read();
        assert_eq!(record["ok"], true, "{name}: {record}");
        // The run after the check prints the same warning again.
        assert_eq!(record["warnings"], 1, "{name}: {record}");
    }
}

#[test]
fn checking_names_first_stops_before_a_run_with_nothing_to_run() {
    let (out, calls) = test_names_run(
        "names-first",
        &["--check-names", "--only-testing", "AppTests/L/testThree"],
    );
    assert_eq!(out.status.code(), Some(3), "{out:?}");
    assert!(
        calls.iter().all(|c| c.contains("-enumerate-tests")),
        "{calls:?}"
    );

    let (out, calls) = test_names_run(
        "names-first-fixed",
        &["--check-names", "--only-testing", "AppTests/S/logout"],
    );
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("✓ Build succeeded"), "{stdout}");
    // Both calls print it.
    assert_eq!(stdout.matches(": unused").count(), 1, "{stdout}");
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert!(
        calls[1].contains("-only-testing:AppTests/S/logout()")
            && !calls[1].contains("-only-testing:AppTests/S/logout "),
        "{calls:?}"
    );
}

const BROKEN: &str = "\
CompileSwift normal arm64 /src/App/ContentView.swift (in target 'SweetpadCIMac' from project 'SweetpadCIApp')
/src/App/ContentView.swift:17:19: error: cannot find 'undefinedSymbol' in scope
** BUILD FAILED **

The following build commands failed:
\tCompileSwift normal arm64 /src/App/ContentView.swift (in target 'SweetpadCIMac' from project 'SweetpadCIApp')
(1 failure)
";

/// The build arguments [`build_with_stub`] passes, for a caller that needs
/// the command itself.
fn build_args(project: &Path) -> Vec<&str> {
    vec![
        "build",
        "--project",
        project.to_str().unwrap(),
        "--scheme",
        "SweetpadCIMac",
        "--configuration",
        "Debug",
        "--destination",
        "platform=macOS",
        "--non-interactive",
    ]
}

/// '--mac' on 'build', 'test' and 'test build' is '--on mac': each builds for
/// 'platform=macOS', and an exported destination yields to it as it would to
/// any typed flag.
#[test]
fn mac_names_the_mac_on_build_and_test() {
    let project = project();
    for verb in [&["build"][..], &["test"], &["test", "build"]] {
        let mut args = verb.to_vec();
        args.extend([
            "--project",
            project.to_str().unwrap(),
            "--scheme",
            "SweetpadCIMac",
            "--configuration",
            "Debug",
            "--mac",
            "--show-command",
            "-o",
            "json",
            "--non-interactive",
        ]);
        let (mut cmd, _home, _cwd) = stub_command("mac", "", 0, &args);
        let out = cmd
            .env("SWEETPAD_DESTINATION", "platform=iOS Simulator,name=Nope")
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        let envelope: Value = serde_json::from_slice(&out.stdout).unwrap();
        let command: Vec<&str> = envelope["data"]["command"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap())
            .collect();
        let destination = command
            .windows(2)
            .find(|pair| pair[0] == "-destination")
            .map(|pair| pair[1]);
        assert_eq!(destination, Some("platform=macOS"), "{args:?}: {command:?}");
    }
}

/// A relative '--project' in a subdirectory, typed in its parent or reached
/// with '-C', builds: xcodebuild runs in the project's directory, so it gets
/// the project by its name there.
#[test]
fn a_relative_project_in_a_subdirectory_builds() {
    let linked = Path::new("link/SweetpadCIApp.xcodeproj");
    let (_, home, cwd) = stub_command("relative", WARNED, 0, &[]);
    std::os::unix::fs::symlink(project().parent().unwrap(), cwd.join("link")).unwrap();
    let elsewhere = tmp("relative-elsewhere");
    let path = format!(
        "{}:{}",
        cwd.join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let chdir = cwd.display().to_string();
    for (dir, lead) in [(&cwd, &[][..]), (&elsewhere, &["-C", chdir.as_str()])] {
        let mut args = lead.to_vec();
        args.extend(build_args(linked));
        args.extend(["-o", "json"]);
        let out = command_in(&home, dir, &args)
            .env("PATH", &path)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");

        args.push("--show-command");
        let out = command_in(&home, dir, &args).output().unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        let envelope: Value = serde_json::from_slice(&out.stdout).unwrap();
        let command = &envelope["data"]["command"];
        let named = command
            .as_array()
            .unwrap()
            .windows(2)
            .find(|pair| pair[0] == "-project")
            .map(|pair| pair[1].clone());
        assert_eq!(named, Some("SweetpadCIApp.xcodeproj".into()), "{command}");
        assert_eq!(envelope["data"]["cwd"], "link", "{envelope}");
    }
}

/// Run `cmd` with stdout and stderr in one file under `dir`, the way a
/// terminal or a `2>&1` capture holds them. Returns the exit code and what
/// the file holds.
fn in_one_file(mut cmd: Command, dir: &Path) -> (Option<i32>, String) {
    let transcript = dir.join("one-file.txt");
    let file = std::fs::File::create(&transcript).unwrap();
    let status = cmd
        .stdout(file.try_clone().unwrap())
        .stderr(file)
        .status()
        .unwrap();
    (status.code(), std::fs::read_to_string(&transcript).unwrap())
}

/// The streamed log already names the compile error and closes on `✗ Build
/// failed`, so where stderr shares its file, output ends there; the exit code
/// still says it failed.
#[test]
fn a_streamed_compile_error_ends_human_output_at_the_banner() {
    let project = project();
    let (cmd, _home, cwd) = stub_command("broken", BROKEN, 65, &build_args(&project));
    let (code, shown) = in_one_file(cmd, &cwd);
    assert_eq!(code, Some(3), "{shown}");
    assert_eq!(shown.lines().last(), Some("✗ Build failed"), "{shown}");
    assert!(
        shown.contains("error: /src/App/ContentView.swift:17:19: cannot find"),
        "{shown}"
    );
    assert_eq!(
        shown.matches("cannot find 'undefinedSymbol'").count(),
        1,
        "{shown}"
    );
    assert!(!shown.contains("error: building"), "{shown}");
}

/// Every verb that builds streams its errors to stdout, and with stderr in
/// one file beside it none of them repeats the errors after the banner.
#[test]
fn no_build_verb_repeats_errors_the_log_just_showed() {
    let project = project();
    let project = project.to_str().unwrap();
    let target = [
        "--project",
        project,
        "--scheme",
        "SweetpadCIMac",
        "--configuration",
        "Debug",
    ];
    let with = |verb: &[&'static str], rest: &[&'static str]| -> Vec<&str> {
        let mut args: Vec<&str> = verb.to_vec();
        args.extend_from_slice(&target);
        args.extend_from_slice(rest);
        args.push("--non-interactive");
        args
    };
    let mac = ["--destination", "platform=macOS"];
    let mut verbs = vec![
        ("once-test", with(&["test"], &mac)),
        ("once-test-build", with(&["test", "build"], &mac)),
    ];
    // A hot-reload session needs a Mac.
    if cfg!(target_os = "macos") {
        verbs.push(("once-session", with(&["app", "run", "--hot", "--mac"], &[])));
    }
    for (tag, args) in verbs {
        let (mut cmd, _home, cwd) = stub_command(tag, BROKEN, 65, &args);
        // The hot session checks for an injection client before it builds.
        let client = cwd.join("client.dylib");
        std::fs::write(&client, b"").unwrap();
        cmd.env("SWEETPAD_HOTRELOAD_DYLIB", &client);
        let (code, shown) = in_one_file(cmd, &cwd);
        assert_eq!(code, Some(3), "{tag}: {shown}");
        assert_eq!(
            shown.matches("cannot find 'undefinedSymbol'").count(),
            1,
            "{tag}: {shown}"
        );
        assert!(!shown.contains("error: building"), "{tag}: {shown}");
        assert!(!shown.contains("error: running"), "{tag}: {shown}");
    }
}

/// With stderr in a file of its own (`2>err.log`), the streamed errors are
/// not in front of the error, so it repeats them and names the command that
/// reads them back.
#[test]
fn a_redirected_stderr_gets_the_errors_the_log_showed() {
    let out = build_with_stub("redirected", BROKEN, 65, &[]);
    assert_eq!(out.status.code(), Some(3), "{out:?}");
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(stdout.lines().last(), Some("✗ Build failed"), "{stdout}");
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.ends_with(
            "error: building the project\n  \
             xcodebuild exited with a non-zero status:\n  \
             error: /src/App/ContentView.swift:17:19: cannot find 'undefinedSymbol' in scope\n\
             tip: run 'sweetpad build diagnostics' to see every error and warning\n"
        ),
        "{stderr}"
    );
}

/// Past the first few errors, the repeat counts the rest and names the
/// command that reads them all back, after a failed `test` build too.
#[test]
fn a_redirected_stderr_counts_the_errors_it_leaves_out() {
    let broken = (1..=5)
        .map(|n| format!("/src/App/ContentView.swift:{n}:9: error: cannot find 'x{n}' in scope\n"))
        .chain(["** BUILD FAILED **\n".to_string()])
        .collect::<Vec<_>>()
        .concat();
    let first_three = (1..=3)
        .map(|n| {
            format!("  error: /src/App/ContentView.swift:{n}:9: cannot find 'x{n}' in scope\n")
        })
        .collect::<Vec<_>>()
        .concat();

    let build = build_with_stub("many-build", &broken, 65, &[]);
    let stderr = String::from_utf8(build.stderr).unwrap();
    assert!(
        stderr.ends_with(&format!(
            "xcodebuild exited with a non-zero status:\n{first_three}  \
             and 2 more error(s)\n\
             tip: run 'sweetpad build diagnostics' to see every error and warning\n"
        )),
        "{stderr}"
    );

    let project = project();
    let mut args = build_args(&project);
    args[0] = "test";
    let test = sweetpad_with_stub("many-test", &broken, 65, &args);
    assert_eq!(test.status.code(), Some(3), "{test:?}");
    let stderr = String::from_utf8(test.stderr).unwrap();
    assert!(
        stderr.ends_with(&format!(
            "error: running the tests\n  \
             xcodebuild test failed before any test ran:\n{first_three}  \
             and 2 more error(s)\n\
             tip: run 'sweetpad build diagnostics' to see every error and warning\n"
        )),
        "{stderr}"
    );
}

/// A `test` whose build fails is the project's last build, so 'build
/// diagnostics' reads that failure back, in place of the build before it.
#[test]
fn build_diagnostics_reads_back_a_failed_test_build() {
    let project = project();
    let args = build_args(&project);
    let (mut build, home, cwd) = stub_command("test-record", WARNED, 0, &args);
    assert!(build.output().unwrap().status.success());

    let mut test_args = args.clone();
    test_args[0] = "test";
    for mode in [&[][..], &["-o", "json"], &["-o", "ndjson"]] {
        write_stub(&cwd, BROKEN, 65);
        let run = [&test_args[..], mode].concat();
        let out = command_in(&home, &cwd, &run).output().unwrap();
        assert_eq!(out.status.code(), Some(3), "{run:?}: {out:?}");

        let read = ["build", "diagnostics", "--project", args[2], "-o", "json"];
        let out = command_in(&home, &cwd, &read).output().unwrap();
        assert!(out.status.success(), "{mode:?}: {out:?}");
        let record: Value = serde_json::from_slice(&out.stdout).unwrap();
        let record = &record["data"];
        assert_eq!(record["ok"], false, "{mode:?}: {record}");
        assert_eq!(record["scheme"], "SweetpadCIMac", "{mode:?}: {record}");
        assert_eq!(record["errors"], 1, "{mode:?}: {record}");
        assert_eq!(
            record["diagnostics"][0]["message"], "cannot find 'undefinedSymbol' in scope",
            "{mode:?}: {record}"
        );

        // A passing build in between puts the record back to its own.
        write_stub(&cwd, WARNED, 0);
        assert!(
            command_in(&home, &cwd, &args)
                .output()
                .unwrap()
                .status
                .success()
        );
    }
}

/// With nothing on the stream to explain it, the trailing error is the only
/// account of the failure and stays.
#[test]
fn a_failure_with_no_parsed_error_keeps_the_trailing_error() {
    let transcript = "Command PhaseScriptExecution failed with a nonzero exit code\n\
                      ** BUILD FAILED **\n";
    let out = build_with_stub("unexplained", transcript, 65, &[]);
    assert_eq!(out.status.code(), Some(3), "{out:?}");
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("error: building the project"), "{stderr}");
    assert!(
        stderr.contains("xcodebuild exited with a non-zero status"),
        "{stderr}"
    );
}

/// The machine-readable modes keep their error object whatever the terminal
/// would have shown.
#[test]
fn a_streamed_compile_error_still_reaches_the_machine_modes() {
    for mode in [["-o", "json"], ["-o", "ndjson"]] {
        let out = build_with_stub(mode[1], BROKEN, 65, &mode);
        assert_eq!(out.status.code(), Some(3), "{mode:?}: {out:?}");
        let envelope: Value = if mode[1] == "ndjson" {
            let text = String::from_utf8(out.stderr).unwrap();
            serde_json::from_str(text.lines().last().unwrap()).unwrap()
        } else {
            serde_json::from_slice(&out.stdout).unwrap()
        };
        assert_eq!(envelope["ok"], false, "{mode:?}");
        assert_eq!(envelope["error"]["code"], "build_failure", "{mode:?}");
        assert!(
            envelope["error"]["message"]
                .as_str()
                .unwrap()
                .starts_with("building the project: xcodebuild exited with a non-zero status"),
            "{mode:?}: {envelope}"
        );
        assert_eq!(
            envelope["error"]["diagnostics"][0]["message"],
            "cannot find 'undefinedSymbol' in scope",
            "{mode:?}"
        );
    }
}

/// Xcode 27 building for a locked iPhone, from `buildlog`'s captured case.
const DESTINATION_TIMEOUT: &str = "\
xcodebuild: error: Timed out waiting for all destinations matching the provided destination specifier to become available


\tDestinations compatible with the \"SweetpadCIApp\" scheme:
\t\t{ platform:iOS, arch:arm64, id:00008110-000559182E90401E, name:Iphone 13, error:Iphone 13 needs to be unlocked to enable development services Please unlock the device. }
";

/// The destination listing is the diagnostic's detail, so `error.message`
/// stays one line and ends on the log it names.
#[test]
fn a_destination_errors_headline_is_one_line() {
    let out = build_with_stub("destination", DESTINATION_TIMEOUT, 70, &["-o", "json"]);
    assert_eq!(out.status.code(), Some(3), "{out:?}");
    let envelope: Value = serde_json::from_slice(&out.stdout).unwrap();
    let message = envelope["error"]["message"].as_str().unwrap();
    assert!(!message.contains('\n'), "{message}");
    assert!(
        message.starts_with(
            "building the project: xcodebuild exited with a non-zero status: xcodebuild: \
             Timed out waiting for all destinations matching the provided destination \
             specifier to become available; full log: "
        ),
        "{message}"
    );
    let diagnostic = envelope["error"]["diagnostics"][0]["message"]
        .as_str()
        .unwrap();
    assert!(
        diagnostic.contains("needs to be unlocked to enable development services"),
        "{diagnostic}"
    );
}

/// A destination error on a physical device closes on the command that says
/// why the device isn't ready, in every mode.
#[test]
fn a_device_destination_error_ends_on_a_device_info_tip() {
    let project = project();
    let build = |tag: &str, mode: &[&str]| {
        let mut args = vec![
            "build",
            "--project",
            project.to_str().unwrap(),
            "--scheme",
            "SweetpadCIMac",
            "--configuration",
            "Debug",
            "--destination",
            "platform=iOS,id=00008110-000559182E90401E",
            "--non-interactive",
        ];
        args.extend_from_slice(mode);
        sweetpad_with_stub(tag, DESTINATION_TIMEOUT, 70, &args)
    };
    let tip = "run 'sweetpad device info 00008110-000559182E90401E' to see why the device \
               isn't ready";

    // A stderr of its own repeats the destination error, and the device's
    // tip still closes it.
    let human = build("device-human", &[]);
    assert_eq!(human.status.code(), Some(3), "{human:?}");
    let stderr = String::from_utf8(human.stderr).unwrap();
    assert_eq!(
        stderr.lines().last(),
        Some(format!("tip: {tip}").as_str()),
        "{stderr}"
    );
    assert!(
        stderr.contains("  error: xcodebuild: Timed out waiting for all destinations"),
        "{stderr}"
    );
    assert!(!stderr.contains("build diagnostics"), "{stderr}");

    let (cmd, _home, cwd) = stub_command(
        "device-one-file",
        DESTINATION_TIMEOUT,
        70,
        &[
            "build",
            "--project",
            project.to_str().unwrap(),
            "--scheme",
            "SweetpadCIMac",
            "--configuration",
            "Debug",
            "--destination",
            "platform=iOS,id=00008110-000559182E90401E",
            "--non-interactive",
        ],
    );
    let (code, shown) = in_one_file(cmd, &cwd);
    assert_eq!(code, Some(3), "{shown}");
    assert_eq!(
        shown.lines().last(),
        Some(format!("tip: {tip}").as_str()),
        "{shown}"
    );
    assert!(!shown.contains("error: building"), "{shown}");

    for mode in [["-o", "json"], ["-o", "ndjson"]] {
        let out = build(&format!("device-{}", mode[1]), &mode);
        assert_eq!(out.status.code(), Some(3), "{mode:?}: {out:?}");
        let envelope: Value = if mode[1] == "ndjson" {
            let text = String::from_utf8(out.stderr).unwrap();
            serde_json::from_str(text.lines().last().unwrap()).unwrap()
        } else {
            serde_json::from_slice(&out.stdout).unwrap()
        };
        assert_eq!(envelope["error"]["tip"], tip, "{mode:?}");
    }
}

/// Xcode 27 given a device id that matches nothing (cut to a few entries):
/// it waits about a minute, then fails with no `** BUILD FAILED **`.
const DESTINATION_NOT_FOUND: &str = "\
xcodebuild: error: Unable to find a device matching the provided destination specifier:
\t\t{ platform:iOS, id:00008110-000A1B2C3D4E5F60 }

\tThe requested device could not be found because no available devices matched the request.

\tDestinations compatible with the \"SweetpadCIApp\" scheme:
\t\t{ platform:iOS, id:dvtdevice-DVTiPhonePlaceholder-iphoneos:placeholder, name:Any iOS Device }
\t\t{ platform:iOS Simulator, arch:arm64, id:F13C004A-0824-4870-B4F2-29AAEE36636E, OS:27.0, name:iPhone 17 }
";

/// With no banner of xcodebuild's own, a destination error still closes on
/// the `✗` line every other failed run ends on, for `build` and for `test`,
/// and the tip that follows it on stderr stays the last word.
#[test]
fn a_destination_error_closes_on_the_failure_banner() {
    let project = project();
    let tip = "tip: run 'sweetpad device info 00008110-000A1B2C3D4E5F60' to see why the \
               device isn't ready";
    for (verb, banner) in [("build", "✗ Build failed"), ("test", "✗ Tests failed")] {
        let out = sweetpad_with_stub(
            &format!("not-found-{verb}"),
            DESTINATION_NOT_FOUND,
            70,
            &[
                verb,
                "--project",
                project.to_str().unwrap(),
                "--scheme",
                "SweetpadCIMac",
                "--configuration",
                "Debug",
                "--destination",
                "platform=iOS,id=00008110-000A1B2C3D4E5F60",
                "--non-interactive",
            ],
        );
        assert_eq!(out.status.code(), Some(3), "{verb}: {out:?}");
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert!(
            stdout.contains("Unable to find a device matching"),
            "{verb}: {stdout}"
        );
        assert_eq!(stdout.lines().last(), Some(banner), "{verb}: {stdout}");
        assert_eq!(
            stdout.matches(banner).count(),
            1,
            "{verb}: one banner: {stdout}"
        );
        let stderr = String::from_utf8(out.stderr).unwrap();
        assert_eq!(stderr.lines().last(), Some(tip), "{verb}: {stderr}");
        assert!(
            stderr.contains(
                "  error: xcodebuild: Unable to find a device matching the provided \
                 destination specifier\n"
            ),
            "{verb}: {stderr}"
        );
    }
}

/// The same error on a destination that is not a physical device has no
/// device to ask about.
#[test]
fn a_destination_error_off_a_device_gets_no_tip() {
    let out = build_with_stub("mac", DESTINATION_TIMEOUT, 70, &["-o", "json"]);
    let envelope: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(envelope["error"].get("tip").is_none(), "{envelope}");
}

/// `app run`'s session build against a stub xcodebuild. The session builds
/// through its own runner rather than `build`'s, and `--hot --mac` reaches that
/// runner without a terminal, since the hot session builds before it launches
/// anything. It checks for an injection client before that build, and a
/// sweetpad built from source may bundle none, so a stand-in file serves as
/// the client. Only the Mac's tests run a session build.
#[cfg(target_os = "macos")]
fn session_with_stub(tag: &str, transcript: &str, status: i32) -> Output {
    let (mut cmd, _home, cwd) = hot_session_command(tag, transcript, status);
    let client = cwd.join("client.dylib");
    std::fs::write(&client, b"").unwrap();
    cmd.env("SWEETPAD_HOTRELOAD_DYLIB", &client)
        .output()
        .expect("failed to run the sweetpad binary")
}

/// The `app run --hot --mac` command [`session_with_stub`] runs, with its
/// directories as [`stub_command`] returns them.
fn hot_session_command(tag: &str, transcript: &str, status: i32) -> (Command, TempDir, TempDir) {
    let project = project();
    stub_command(
        tag,
        transcript,
        status,
        &[
            "app",
            "run",
            "--hot",
            "--mac",
            "--project",
            project.to_str().unwrap(),
            "--scheme",
            "SweetpadCIMac",
            "--configuration",
            "Debug",
            "--non-interactive",
        ],
    )
}

/// `--hot` looks for its injection client before it builds, so a run with
/// none fails at once, exits as a missing tool, and says where it looked.
#[test]
fn a_hot_run_with_no_injection_client_fails_before_building() {
    let (mut cmd, _home, cwd) = hot_session_command("no-client", BROKEN, 65);
    let missing = cwd.join("no-such-client.dylib");
    let out = cmd
        .env("SWEETPAD_HOTRELOAD_DYLIB", &missing)
        .output()
        .expect("failed to run the sweetpad binary");
    assert_eq!(out.status.code(), Some(5), "{out:?}");
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(!stdout.contains("Compiling"), "{stdout}");
    assert!(!stdout.contains("Build failed"), "{stdout}");
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains(&format!(
            "SWEETPAD_HOTRELOAD_DYLIB points at {}, which doesn't exist",
            missing.display()
        )),
        "{stderr}"
    );
    assert!(!stderr.contains("building"), "{stderr}");
}

/// `app run <flags>` on a simulator in a project whose sweetpad.toml sets
/// `[run] hot = true`, against stubs: xcodebuild fails the build, `xcrun`
/// lists one booted simulator and answers everything else, and `open` does
/// nothing, so no Simulator window comes up.
fn hot_default_run(tag: &str, flags: &[&str], json: bool) -> Output {
    use std::os::unix::fs::PermissionsExt;

    let cwd = tmp(&format!("{tag}-project"));
    let copied = std::process::Command::new("cp")
        .arg("-R")
        .arg(project())
        .arg(&*cwd)
        .status()
        .unwrap();
    assert!(copied.success());
    std::fs::write(cwd.join("sweetpad.toml"), "[run]\nhot = true\n").unwrap();
    let project = cwd.join("SweetpadCIApp.xcodeproj");
    let mut args = vec![
        "app",
        "run",
        "--project",
        project.to_str().unwrap(),
        "--scheme",
        "SweetpadCIApp",
        "--configuration",
        "Debug",
        "--destination",
        "platform=iOS Simulator,id=AAAAAAAA-0000-0000-0000-000000000000",
        "--non-interactive",
    ];
    args.extend_from_slice(flags);
    if json {
        args.push("--json");
    }
    let (mut cmd, _home, stub) = stub_command(tag, BROKEN, 65, &args);
    let executable = |name: &str, body: &str| {
        let path = stub.join("bin").join(name);
        std::fs::write(&path, body).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    executable(
        "xcrun",
        "#!/bin/sh\n\
         if [ \"$2\" = list ]; then\n\
         echo '{\"devices\":{\"com.apple.CoreSimulator.SimRuntime.iOS-26-0\":[{\"udid\":\
         \"AAAAAAAA-0000-0000-0000-000000000000\",\"name\":\"iPhone 17\",\"state\":\"Booted\",\
         \"isAvailable\":true}]}}'\n\
         fi\n",
    );
    executable("open", "#!/bin/sh\n");
    let client = stub.join("client.dylib");
    std::fs::write(&client, b"").unwrap();
    cmd.env("SWEETPAD_HOTRELOAD_DYLIB", &client)
        .output()
        .expect("failed to run the sweetpad binary")
}

/// A committed `[run] hot = true` yields to the flags that ask for a run a
/// hot session can't be, with a note, so the agent-facing `--no-logs` builds
/// in any project instead of being refused. A typed '--hot' still refuses.
#[test]
fn the_hot_default_yields_to_no_logs_detach_and_wait_for_debugger() {
    for (tag, flags) in [
        ("yield-no-logs", &["--no-logs"][..]),
        ("yield-detach", &["--detach"][..]),
        ("yield-debugger", &["--wait-for-debugger"][..]),
    ] {
        let out = hot_default_run(tag, flags, false);
        // The run went on to build, which the stub fails.
        assert_eq!(out.status.code(), Some(3), "{tag}: {out:?}");
        let stderr = String::from_utf8(out.stderr).unwrap();
        assert!(
            stderr.contains(&format!(
                "hot reload off for this run: the '[run] hot = true' default yields to '{}'",
                flags[0]
            )),
            "{tag}: {stderr}"
        );
        assert!(!stderr.contains("isn't supported"), "{tag}: {stderr}");
        assert!(!stderr.contains("hot reload on"), "{tag}: {stderr}");
    }

    // The machine form carries no note, just the build's own error.
    let out = hot_default_run("yield-json", &["--no-logs"], true);
    assert_eq!(out.status.code(), Some(3), "{out:?}");
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(!stderr.contains("hot reload off"), "{stderr}");
    let envelope: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(envelope["error"]["code"], "build_failure");

    let out = hot_default_run("typed-hot", &["--hot", "--no-logs"], false);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains("--no-logs isn't supported with --hot"),
        "{stderr}"
    );
}

/// The session's build closes on the same banner as `build`'s, whether
/// xcodebuild printed one (a compile error) or not (a destination error).
/// A hot-reload session needs a Mac.
#[test]
#[cfg(target_os = "macos")]
fn the_run_sessions_build_ends_on_the_banner_too() {
    for (tag, transcript, status) in [
        ("session", BROKEN, 65),
        ("session-destination", DESTINATION_NOT_FOUND, 70),
    ] {
        let out = session_with_stub(tag, transcript, status);
        assert_eq!(out.status.code(), Some(3), "{tag}: {out:?}");
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert_eq!(
            stdout.lines().last(),
            Some("✗ Build failed"),
            "{tag}: {stdout}"
        );
        assert_eq!(
            stdout.matches("✗ Build failed").count(),
            1,
            "{tag}: {stdout}"
        );
        let stderr = String::from_utf8(out.stderr).unwrap();
        assert!(
            stderr.contains(
                "error: building the app\n  xcodebuild exited with a non-zero status:\n  error: "
            ),
            "{tag}: {stderr}"
        );
    }
}

/// Xcode 26 failing on a package build-tool plugin nobody has approved, which
/// it names only in the list of failed commands.
const BLOCKED: &str = "\
Prepare packages
Validate plug-in \u{201c}SwiftLintPlugin\u{201d} in package \u{201c}swiftlint\u{201d}
** BUILD FAILED **

The following build commands failed:
\tValidate plug-in \u{201c}SwiftLintPlugin\u{201d} in package \u{201c}swiftlint\u{201d}
\tBuilding workspace SweetpadCIApp with scheme SweetpadCIMac and configuration Debug
(2 failures)
";

/// No diagnostic explains a build blocked on plugin approval, so both `build`
/// and the run session end on the flag that gets past it. A hot-reload
/// session needs a Mac.
#[test]
#[cfg(target_os = "macos")]
fn a_blocked_build_names_the_flag_in_the_run_session_too() {
    let build = build_with_stub("blocked-build", BLOCKED, 65, &[]);
    let session = session_with_stub("blocked-session", BLOCKED, 65);
    for out in [build, session] {
        assert_eq!(out.status.code(), Some(3), "{out:?}");
        let stderr = String::from_utf8(out.stderr).unwrap();
        assert!(
            stderr.contains(
                "the build is blocked, not broken: SwiftLintPlugin build-tool plugin must be \
                 approved before it can run"
            ),
            "{stderr}"
        );
        assert!(
            stderr.contains("retry with '-- -skipPackagePluginValidation'"),
            "{stderr}"
        );
    }
}

/// The error object says a build is blocked, and how past it, apart from the
/// message, so a caller doesn't read the headline to tell.
#[test]
fn a_blocked_builds_error_object_carries_the_way_past() {
    let out = build_with_stub("blocked-json", BLOCKED, 65, &["--json"]);
    assert_eq!(out.status.code(), Some(3), "{out:?}");
    let envelope: Value = serde_json::from_slice(&out.stdout).unwrap();
    let blocker = envelope["error"]["blocker"].as_str().unwrap_or_default();
    assert!(
        blocker.contains("retry with '-- -skipPackagePluginValidation'"),
        "{envelope}"
    );
}

/// A 24x80 pty: the master end, and the slave end a child takes as its
/// terminal.
fn pty() -> (std::fs::File, OwnedFd) {
    use std::os::fd::FromRawFd;

    let (mut master, mut slave) = (0, 0);
    let mut size = libc::winsize {
        ws_row: 24,
        ws_col: 80,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // Safety: openpty(3) writes two fresh fds on success, each owned by the
    // wrapper built from it below.
    let rc = unsafe {
        libc::openpty(
            &raw mut master,
            &raw mut slave,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &raw mut size,
        )
    };
    assert_eq!(rc, 0, "openpty: {}", std::io::Error::last_os_error());
    unsafe {
        (
            std::fs::File::from_raw_fd(master),
            OwnedFd::from_raw_fd(slave),
        )
    }
}

/// What to type on a pty: each `(prompt, keys)` pair's keys once its prompt
/// shows.
type Steps<'a> = [(&'a str, &'a str)];

/// Run `cmd` on a pty for its stdin, stdout and stderr, typing each step's
/// keys once its prompt shows in what the child wrote after the previous
/// step's keys. Returns the exit status and everything the child wrote. CI's
/// own variables are dropped, since they make every run non-interactive.
fn on_pty(mut cmd: Command, steps: &Steps) -> (ExitStatus, String) {
    use std::io::{Read, Write};
    use std::process::Stdio;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    let (mut master, slave) = pty();
    cmd.env_remove("CI")
        .env_remove("SWEETPAD_NONINTERACTIVE")
        .stdin(Stdio::from(slave.try_clone().unwrap()))
        .stdout(Stdio::from(slave.try_clone().unwrap()))
        .stderr(Stdio::from(slave));
    let mut child = cmd.spawn().unwrap();
    // The master reads end of file only once no slave end is open, and `cmd`
    // still holds the parent's copies.
    drop(cmd);
    let transcript = Arc::new(Mutex::new(Vec::new()));
    let reader = {
        let transcript = Arc::clone(&transcript);
        let mut master = master.try_clone().unwrap();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n @ 1..) = master.read(&mut buf) {
                transcript.lock().unwrap().extend_from_slice(&buf[..n]);
            }
        })
    };
    let shown = || String::from_utf8_lossy(&transcript.lock().unwrap()).into_owned();

    let deadline = Instant::now() + Duration::from_secs(60);
    let mut steps = steps.iter();
    let mut next = steps.next();
    let mut seen = 0;
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            panic!("still running after a minute:\n{}", shown());
        }
        if let Some((prompt, keys)) = next {
            let so_far = shown();
            if so_far[seen..].contains(prompt) {
                master.write_all(keys.as_bytes()).unwrap();
                seen = so_far.len();
                next = steps.next();
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    reader.join().unwrap();
    (status, shown())
}

/// Quitting a session whose only build failed exits 3, the code `build` gives
/// the same failure. The one-time tip waits for a command that succeeds rather
/// than printing under the error.
#[test]
fn quitting_a_session_whose_build_failed_exits_as_a_failed_build() {
    let project = project();
    let (session, home, _cwd) = stub_command(
        "quit",
        BROKEN,
        65,
        &[
            "app",
            "run",
            "--mac",
            "--project",
            project.to_str().unwrap(),
            "--scheme",
            "SweetpadCIMac",
            "--configuration",
            "Debug",
        ],
    );
    let (status, shown) = on_pty(
        session,
        &[("q quit", "h"), ("q quit (terminate the app)", "q")],
    );
    assert_eq!(status.code(), Some(3), "{shown}");
    assert!(
        shown.contains("the last build failed, so nothing was launched"),
        "{shown}"
    );
    // With nothing launched there is no log stream, so no level keys to offer.
    assert!(!shown.contains("log level"), "{shown}");
    let tip = "(this tip shows once)";
    assert!(!shown.contains(tip), "{shown}");

    let (mut help, _help_home, _help_cwd) = stub_command("quit-help", "", 0, &["help"]);
    help.env("XDG_STATE_HOME", &*home);
    let (status, shown) = on_pty(help, &[]);
    assert!(status.success(), "{shown}");
    assert!(shown.contains(tip), "{shown}");
}

/// An `app run --mac` session against a stub xcodebuild whose builds from the
/// `slow_from`th on compile until interrupted, while earlier ones succeed at
/// once and leave a product that stays up: a script standing in for the app,
/// in the DerivedData the session is pointed at.
fn launchable_session(tag: &str, slow_from: u32) -> (Command, [TempDir; 3]) {
    use std::os::unix::fs::PermissionsExt;

    let project = project();
    let derived = tmp(&format!("{tag}-dd"));
    let (session, home, cwd) = stub_command(
        tag,
        "",
        0,
        &[
            "app",
            "run",
            "--mac",
            "--project",
            project.to_str().unwrap(),
            "--scheme",
            "SweetpadCIMac",
            "--configuration",
            "Debug",
            "--",
            "-derivedDataPath",
            derived.to_str().unwrap(),
        ],
    );
    let executable = |path: &Path, body: &str| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    executable(
        &cwd.join("bin/xcodebuild"),
        &format!(
            "#!/bin/sh\n\
             n=$(( $(cat \"$0.builds\" 2>/dev/null || echo 0) + 1 ))\n\
             echo $n > \"$0.builds\"\n\
             if [ $n -ge {slow_from} ]; then\n\
             echo \"CompileSwift normal arm64 /src/App/ContentView.swift (in target 'SweetpadCIMac' from project 'SweetpadCIApp')\"\n\
             exec sleep 30\n\
             fi\n\
             echo '** BUILD SUCCEEDED **'\n"
        ),
    );
    executable(
        &derived.join("Build/Products/Debug/SweetpadCIMac.app/Contents/MacOS/SweetpadCIMac"),
        "#!/bin/sh\nexec sleep 60\n",
    );
    (session, [home, cwd, derived])
}

/// An `app run --mac` session plus `extra` flags, whose build succeeds at once
/// and whose product writes AppKit's note about `-ApplePersistenceIgnoreState`
/// to stderr, as a real app launched with it does, then `stderr marker` on
/// the same pipe, and stays up.
fn persistence_note_session(tag: &str, extra: &[&str]) -> (Command, [TempDir; 3]) {
    use std::os::unix::fs::PermissionsExt;

    let project = project();
    let derived = tmp(&format!("{tag}-dd"));
    let mut args = vec![
        "app",
        "run",
        "--mac",
        "--project",
        project.to_str().unwrap(),
        "--scheme",
        "SweetpadCIMac",
        "--configuration",
        "Debug",
    ];
    args.extend_from_slice(extra);
    args.extend_from_slice(&["--", "-derivedDataPath", derived.to_str().unwrap()]);
    let (session, home, cwd) = stub_command(tag, "** BUILD SUCCEEDED **\n", 0, &args);
    let app = derived.join("Build/Products/Debug/SweetpadCIMac.app/Contents/MacOS/SweetpadCIMac");
    std::fs::create_dir_all(app.parent().unwrap()).unwrap();
    std::fs::write(
        &app,
        "#!/bin/sh\n\
         echo '2026-09-27 00:01:39.396 SweetpadCIMac[34229:21532494] ApplePersistenceIgnoreState: \
         Existing state will not be touched. New state will be written to \
         /var/folders/T/dev.sweetpad.ci.mac.savedState' >&2\n\
         echo 'stderr marker' >&2\n\
         exec sleep 60\n",
    )
    .unwrap();
    std::fs::set_permissions(&app, std::fs::Permissions::from_mode(0o755)).unwrap();
    (session, [home, cwd, derived])
}

/// AppKit's note that `-ApplePersistenceIgnoreState YES` took effect is about
/// sweetpad's launch when sweetpad added the argument, so the session leaves
/// it out of the app's output. Passed by the caller, the argument is the
/// caller's, and so is the note.
#[test]
fn the_session_hides_appkits_note_about_the_argument_sweetpad_added() {
    let note = "Existing state will not be touched";

    let (session, _dirs) = persistence_note_session("note-ours", &[]);
    let (status, shown) = on_pty(session, &[("stderr marker", "q")]);
    assert_eq!(status.code(), Some(0), "{shown}");
    assert!(!shown.contains(note), "{shown}");

    let (session, _dirs) = persistence_note_session(
        "note-theirs",
        &["--arg", "-ApplePersistenceIgnoreState", "--arg", "YES"],
    );
    let (status, shown) = on_pty(session, &[("stderr marker", "q")]);
    assert_eq!(status.code(), Some(0), "{shown}");
    assert!(shown.contains(note), "{shown}");
}

/// Copy the directory tree at `from` to `to`.
fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// A copy of [`project`] beside a `sweetpad.toml`, and a stub xcodebuild
/// that records its arguments, one per line, in `argv.txt`. The stub fails
/// a second '-xcconfig' with the message xcodebuild gives it and otherwise
/// succeeds.
struct RecordingProject {
    home: TempDir,
    cwd: TempDir,
}

impl RecordingProject {
    fn new(tag: &str, sweetpad_toml: &str) -> Self {
        use std::os::unix::fs::PermissionsExt;

        let home = tmp(&format!("{tag}-home"));
        let cwd = tmp(&format!("{tag}-cwd"));
        copy_dir(&project(), &cwd.join("SweetpadCIApp.xcodeproj"));
        std::fs::write(cwd.join("sweetpad.toml"), sweetpad_toml).unwrap();
        std::fs::create_dir_all(cwd.join("bin")).unwrap();
        std::fs::create_dir_all(cwd.join("Developer")).unwrap();
        let stub = cwd.join("bin/xcodebuild");
        std::fs::write(
            &stub,
            format!(
                "#!/bin/sh\n\
                 printf '%s\\n' \"$@\" > '{}'\n\
                 n=0\n\
                 for a in \"$@\"; do [ \"$a\" = -xcconfig ] && n=$((n + 1)); done\n\
                 if [ $n -gt 1 ]; then\n\
                 echo \"xcodebuild: error: option '-xcconfig' may only be provided once\" >&2\n\
                 exit 64\n\
                 fi\n\
                 echo '** BUILD SUCCEEDED **'\n",
                cwd.join("argv.txt").display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
        Self { home, cwd }
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    /// `sweetpad args` in the project, with the stub first on `PATH` and
    /// every home it reads, Xcode's included, in the scratch home.
    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_sweetpad"));
        // These tests stub xcodebuild, which Linux hosts never run.
        cmd.env("SWEETPAD_ENGINE", "xcodebuild");
        cmd.args(args)
            .current_dir(&self.cwd)
            .env("HOME", &self.home)
            .env("CFFIXED_USER_HOME", &self.home)
            .env("XDG_STATE_HOME", &self.home)
            .env("XDG_CONFIG_HOME", &self.home)
            .env("XDG_CACHE_HOME", &self.home)
            .env("DEVELOPER_DIR", self.cwd.join("Developer"))
            .env(
                "PATH",
                format!(
                    "{}:{}",
                    self.cwd.join("bin").display(),
                    std::env::var("PATH").unwrap_or_default()
                ),
            );
        cmd
    }

    /// The arguments the stub xcodebuild was last run with.
    fn argv(&self) -> Vec<String> {
        std::fs::read_to_string(self.cwd.join("argv.txt"))
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect()
    }
}

/// xcodebuild fails a second '-xcconfig' with "option '-xcconfig' may only be
/// provided once", which the stub replays for any repeat. The one typed after
/// '--' replaces the one in `sweetpad.toml`, the rest of the file's arguments
/// still reach the build, and '-v' says what was left out.
#[test]
fn a_typed_xcconfig_replaces_the_one_in_sweetpad_toml() {
    let project = RecordingProject::new(
        "single-use",
        "[xcodebuild]\nargs = [\"-xcconfig\", \"a.xcconfig\", \"-skipMacroValidation\"]\n",
    );
    let build = |mode: &str| {
        project.run(&[
            "build",
            "--scheme",
            "SweetpadCIMac",
            "--configuration",
            "Debug",
            "--destination",
            "platform=macOS",
            "--non-interactive",
            mode,
            "--",
            "-xcconfig",
            "b.xcconfig",
        ])
    };

    let out = build("--json");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    let passed = project.argv();
    let at = passed.iter().position(|a| a == "-xcconfig").unwrap();
    assert_eq!(passed[at + 1], "b.xcconfig", "{passed:?}");
    assert_eq!(passed.iter().filter(|a| *a == "-xcconfig").count(), 1);
    assert!(
        passed.iter().any(|a| a == "-skipMacroValidation"),
        "{passed:?}"
    );
    assert!(!stderr.contains("leaving out"), "{stderr}");

    let out = build("-v");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert!(
        stderr.contains(
            "leaving out sweetpad.toml's '-xcconfig a.xcconfig': the '-xcconfig' typed after \
             '--' replaces it, and xcodebuild takes '-xcconfig' only once"
        ),
        "{stderr}"
    );
}

/// `settings show` takes a `--` tail the way a build does: a typed setting
/// wins over the file's, and a typed `-xcconfig` replaces the file's.
#[test]
fn settings_show_previews_a_typed_tail() {
    let project = RecordingProject::new(
        "settings-tail",
        "[xcodebuild]\nargs = [\"PRODUCT_NAME=Alpha\", \"-xcconfig\", \"a.xcconfig\"]\n",
    );
    std::fs::write(project.cwd.join("a.xcconfig"), "SWEETPAD_FROM = a\n").unwrap();
    std::fs::write(project.cwd.join("b.xcconfig"), "SWEETPAD_FROM = b\n").unwrap();
    let show = |key: &str, tail: &[&str]| {
        let mut args = vec![
            "settings",
            "show",
            "--scheme",
            "SweetpadCIMac",
            "--configuration",
            "Debug",
            "--non-interactive",
            "--key",
            key,
        ];
        if !tail.is_empty() {
            args.push("--");
            args.extend_from_slice(tail);
        }
        let out = project.run(&args);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    };
    assert_eq!(show("PRODUCT_NAME", &[]), "Alpha");
    assert_eq!(show("PRODUCT_NAME", &["PRODUCT_NAME=Beta"]), "Beta");
    assert_eq!(show("SWEETPAD_FROM", &[]), "a");
    assert_eq!(show("SWEETPAD_FROM", &["-xcconfig", "b.xcconfig"]), "b");
}

/// `xcodebuild` finds the account's home and cache directory from the
/// system: a redirected `HOME` doesn't move the DerivedData it builds into,
/// a custom `TMPDIR` doesn't move its `CACHE_ROOT`, and `CFFIXED_USER_HOME`
/// moves the home. `settings show` places them the same way, so the product
/// sweetpad looks for is the one the build wrote.
#[test]
#[cfg(target_os = "macos")]
fn settings_show_finds_the_home_and_cache_dir_as_xcodebuild_does() {
    let project = RecordingProject::new("settings-home", "");
    let show = |key: &str, fixed_home: bool| {
        let mut cmd = project.command(&[
            "settings",
            "show",
            "--scheme",
            "SweetpadCIMac",
            "--configuration",
            "Debug",
            "--non-interactive",
            "--key",
            key,
        ]);
        cmd.env("TMPDIR", &*project.home);
        if !fixed_home {
            cmd.env_remove("CFFIXED_USER_HOME");
        }
        let out = cmd.output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    };
    let fake = sweetpad_lib::project::without_private_root(&project.home);
    let fake = fake.to_str().unwrap();

    let build_dir = show("BUILD_DIR", false);
    assert!(!build_dir.starts_with(fake), "{build_dir}");
    if std::env::var_os("CFFIXED_USER_HOME").is_none() {
        let home = sweetpad_lib::host::home().unwrap();
        let store = format!("{}/Library/Developer/Xcode/DerivedData/", home.display());
        assert!(build_dir.starts_with(&store), "{build_dir}");
    }
    let fixed = show("BUILD_DIR", true);
    let store = format!("{fake}/Library/Developer/Xcode/DerivedData/");
    assert!(fixed.starts_with(&store), "{fixed}");
    assert_eq!(show("HOME", true), fake);

    let cache_root = show("CACHE_ROOT", false);
    assert!(!cache_root.starts_with(fake), "{cache_root}");
    let cache_dir = sweetpad_lib::host::darwin_user_cache_dir().unwrap();
    let tools = format!(
        "{}/com.apple.DeveloperTools/",
        cache_dir.to_string_lossy().trim_end_matches('/')
    );
    assert!(cache_root.starts_with(&tools), "{cache_root}");
}

/// `clean` takes the file's arguments, which can move the products, and
/// leaves out a flag `xcodebuild clean` fails on ("The flag
/// -enableCodeCoverage is only supported when testing").
#[test]
fn clean_takes_the_arguments_in_sweetpad_toml() {
    let project = RecordingProject::new(
        "clean-args",
        "[xcodebuild]\nargs = [\"SYMROOT=build\", \"-enableCodeCoverage\", \"YES\", \
         \"-xcconfig\", \"ci.xcconfig\"]\n",
    );
    let out = project.run(&[
        "clean",
        "--scheme",
        "SweetpadCIMac",
        "--configuration",
        "Debug",
        "--non-interactive",
        "--json",
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let passed = project.argv();
    assert_eq!(passed[0], "clean", "{passed:?}");
    assert!(passed.iter().any(|a| a == "SYMROOT=build"), "{passed:?}");
    assert!(
        passed.windows(2).any(|w| w == ["-xcconfig", "ci.xcconfig"]),
        "{passed:?}"
    );
    assert!(
        !passed
            .iter()
            .any(|a| a == "-enableCodeCoverage" || a == "YES"),
        "{passed:?}"
    );
}

/// A value spelled like the flag '--coverage' or '--retry-flaky' passes
/// itself is its own flag's value, as xcodebuild reads it, in the file and in
/// the typed tail: 'test' neither leaves it out nor refuses it.
#[test]
fn a_value_spelled_like_a_test_flags_twin_stays_with_its_flag() {
    fn command(project: &RecordingProject, extra: &[&str]) -> Vec<String> {
        let mut args = vec![
            "test",
            "--scheme",
            "SweetpadCIMac",
            "--configuration",
            "Debug",
            "--mac",
            "--show-command",
            "-o",
            "json",
            "--non-interactive",
        ];
        args.extend_from_slice(extra);
        let out = project.run(&args);
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let envelope: Value = serde_json::from_slice(&out.stdout).unwrap();
        envelope["data"]["command"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap().to_string())
            .collect()
    }

    let file = RecordingProject::new(
        "twin-value-file",
        "[xcodebuild]\nargs = [\"-xcconfig\", \"-enableCodeCoverage\"]\n",
    );
    let passed = command(&file, &["--coverage"]);
    assert!(
        passed
            .windows(2)
            .any(|w| w == ["-xcconfig", "-enableCodeCoverage"]),
        "{passed:?}"
    );
    assert!(
        passed
            .windows(2)
            .any(|w| w == ["-enableCodeCoverage", "YES"]),
        "{passed:?}"
    );

    let typed = RecordingProject::new("twin-value-tail", "");
    let passed = command(
        &typed,
        &["--retry-flaky", "2", "--", "-xcconfig", "-test-iterations"],
    );
    assert!(
        passed.ends_with(&["-xcconfig".to_string(), "-test-iterations".to_string()]),
        "{passed:?}"
    );
    assert!(
        passed.windows(2).any(|w| w == ["-test-iterations", "2"]),
        "{passed:?}"
    );
}

/// A session exits by how it ends. Ctrl-C while a build runs cancels it,
/// exit 6, whether or not the app ran before; a quit at the prompt, by 'q'
/// or by Ctrl-C, exits 0 once the app has run.
#[test]
fn a_session_exits_by_how_it_ended() {
    let endings: [(&str, u32, &Steps, i32); 4] = [
        ("end-q", 2, &[("h keys", "q")], 0),
        ("end-ctrl-c", 2, &[("h keys", "\u{3}")], 0),
        (
            "end-rebuild",
            2,
            &[("h keys", "r"), ("Compiling", "\u{3}")],
            6,
        ),
        ("end-first-build", 1, &[("Compiling", "\u{3}")], 6),
    ];
    for (tag, slow_from, steps, code) in endings {
        let (session, _dirs) = launchable_session(tag, slow_from);
        let (status, shown) = on_pty(session, steps);
        assert_eq!(status.code(), Some(code), "{tag}: {shown}");
        if code == 6 {
            assert!(shown.contains("Build cancelled"), "{tag}: {shown}");
        } else {
            assert!(shown.contains("Launched in"), "{tag}: {shown}");
        }
    }
}

/// Put an xcodebuild in `cwd/bin` that leaves in its `TMPDIR` what a real
/// build does, then succeeds: a `TemporaryDirectory.*` holding the driver's
/// `.keep-directory`, from the build service's `swiftc --version`, and one of
/// SwiftPM's lock files.
fn write_leaving_stub(cwd: &Path) {
    use std::os::unix::fs::PermissionsExt;

    let stub = cwd.join("bin/xcodebuild");
    std::fs::write(
        &stub,
        "#!/bin/sh\nd=$(mktemp -d \"$TMPDIR/TemporaryDirectory.XXXXXX\") || exit 1\n\
         : > \"$d/.keep-directory\"\n: > \"$TMPDIR/_Users_stub_.swiftpm.lock\"\n\
         echo '** BUILD SUCCEEDED **'\n",
    )
    .unwrap();
    std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A `TMPDIR` for one command, holding a driver's directory from before it
/// started.
fn tmpdir_with_theirs(tag: &str) -> TempDir {
    let tmp = tmp(&format!("{tag}-tmp"));
    std::fs::create_dir(tmp.join("TemporaryDirectory.theirs")).unwrap();
    std::fs::write(tmp.join("TemporaryDirectory.theirs/.keep-directory"), "").unwrap();
    tmp
}

/// The names in `dir` but the `.git` [`tmp`] stops discovery with, sorted.
fn tmpdir_entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name != ".git")
        .collect();
    names.sort();
    names
}

/// A build keeps the user's `TMPDIR`, where SwiftPM's locks are shared, and
/// removes the `TemporaryDirectory.*` its xcodebuild left there once it
/// exits, in every output mode. The lock and a directory that was there
/// before the build stay.
#[test]
fn a_build_removes_what_its_xcodebuild_left_in_tmpdir() {
    let project = project();
    let modes: [(&str, &[&str]); 4] = [
        ("human", &[]),
        ("json", &["-o", "json"]),
        ("ndjson", &["-o", "ndjson"]),
        ("verbose", &["-v"]),
    ];
    for (tag, mode) in modes {
        let tag = format!("leftovers-{tag}");
        let tmp = tmpdir_with_theirs(&tag);
        let mut args = build_args(&project);
        args.extend_from_slice(mode);
        let (mut cmd, _home, cwd) = stub_command(&tag, "", 0, &args);
        write_leaving_stub(&cwd);
        let out = cmd.env("TMPDIR", &*tmp).output().unwrap();
        assert!(out.status.success(), "{tag}: {out:?}");
        assert_eq!(
            tmpdir_entries(&tmp),
            ["TemporaryDirectory.theirs", "_Users_stub_.swiftpm.lock"],
            "{tag}: the stub never ran, or its leftovers stayed"
        );
    }
}

/// The build an `app run` session runs itself cleans up the same way.
#[test]
fn a_session_removes_what_its_build_left_in_tmpdir() {
    let tmp = tmpdir_with_theirs("leftovers-session");
    let (mut session, dirs) = persistence_note_session("leftovers-session", &[]);
    write_leaving_stub(&dirs[1]);
    session.env("TMPDIR", &*tmp);
    let (status, shown) = on_pty(session, &[("stderr marker", "q")]);
    assert_eq!(status.code(), Some(0), "{shown}");
    assert_eq!(
        tmpdir_entries(&tmp),
        ["TemporaryDirectory.theirs", "_Users_stub_.swiftpm.lock"],
        "the stub never ran, or its leftovers stayed"
    );
}
