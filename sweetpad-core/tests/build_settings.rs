//! Library-level coverage of the build-settings orchestration
//! (`build_settings::resolve_build_settings`) — the behaviours previously
//! exercised end-to-end through the (removed) CLI `build-settings` command.

// Test helpers take owned options and assert on a literal `.sdk` suffix; the
// pedantic lints for those don't apply in tests.
#![allow(
    clippy::needless_pass_by_value,
    clippy::case_sensitive_file_extension_comparisons
)]

use std::collections::BTreeMap;
use std::path::PathBuf;

use sweetpad_core::build_settings::{self, BuildSettingsOptions, TargetSettings};
use sweetpad_core::scratch::ScratchDir;
use sweetpad_lib::destination::parse_destination_arg;

fn fixtures_root() -> PathBuf {
    PathBuf::from(env!("SWEETPAD_LIB_DIR")).join("fixtures")
}

fn scratch_proj() -> PathBuf {
    fixtures_root().join("_synthetic-xcconfigs/xcode-26.5.0/project/Scratch.xcodeproj")
}

fn kingfisher_proj() -> PathBuf {
    fixtures_root().join("kingfisher/xcode-26.5.0/raw/Kingfisher.xcodeproj")
}

fn xcconfig_fixture(name: &str) -> PathBuf {
    fixtures_root().join(format!(
        "_synthetic-xcconfigs/xcode-26.5.0/xcconfigs/{name}.xcconfig"
    ))
}

/// [`build_settings::resolve_build_settings`] with the catalog cached in
/// Cargo's scratch space for integration tests. These resolve against the
/// active Xcode, whose parsed catalog would otherwise be cached in the user's
/// `~/.cache/sweetpad`.
fn resolve_build_settings(mut opts: BuildSettingsOptions) -> Result<Vec<TargetSettings>, String> {
    opts.catalog_cache.get_or_insert_with(|| {
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("sweetpad-catalog.bin")
    });
    build_settings::resolve_build_settings(&opts)
}

/// Resolve a single target and return its settings map.
fn resolve_one(opts: BuildSettingsOptions) -> BTreeMap<String, String> {
    let mut out = resolve_build_settings(opts).unwrap();
    assert_eq!(out.len(), 1, "expected exactly one resolved target");
    out.remove(0).settings
}

fn scratch_opts() -> BuildSettingsOptions {
    BuildSettingsOptions {
        project: Some(scratch_proj()),
        target: Some("Scratch".to_string()),
        configuration: "Debug".to_string(),
        sdk: "macosx".to_string(),
        arch: "arm64".to_string(),
        ..Default::default()
    }
}

fn kingfisher_opts() -> BuildSettingsOptions {
    BuildSettingsOptions {
        project: Some(kingfisher_proj()),
        target: Some("Kingfisher".to_string()),
        configuration: "Debug".to_string(),
        sdk: "macosx".to_string(),
        arch: "arm64".to_string(),
        ..Default::default()
    }
}

#[test]
fn scratch_debug_resolves_against_active_xcode() {
    // No xcode/xcspec_root: resolves against the active Xcode's specs + SDKs
    // (matching xcodebuild), so Apple's defaults layer under the project's.
    let s = resolve_one(scratch_opts());
    assert_eq!(
        s.get("ALWAYS_SEARCH_USER_PATHS").map(String::as_str),
        Some("NO")
    );
    assert_eq!(
        s.get("MACOSX_DEPLOYMENT_TARGET").map(String::as_str),
        Some("12.0")
    );
    assert_eq!(s.get("SWIFT_VERSION").map(String::as_str), Some("5.0"));
    assert_eq!(s.get("PRODUCT_NAME").map(String::as_str), Some("Scratch"));
    // `macosx` SDKROOT resolves to the active Xcode's absolute macOS SDK path
    // (e.g. `…/MacOSX15.5.sdk` on Xcode 16.4, `…/MacOSX.sdk` on others).
    let sdkroot = s.get("SDKROOT").expect("SDKROOT present");
    assert!(
        sdkroot.contains("MacOSX") && sdkroot.ends_with(".sdk"),
        "SDKROOT = {sdkroot}"
    );
}

#[test]
fn command_line_overrides_win_over_the_project_in_order() {
    // `xcodebuild … PRODUCT_NAME=A PRODUCT_NAME=B` builds `B`, and what
    // derives from the setting follows it.
    let opts = BuildSettingsOptions {
        overrides: vec![
            ("PRODUCT_NAME".to_string(), "First".to_string()),
            ("PRODUCT_NAME".to_string(), "Renamed".to_string()),
            (
                "PRODUCT_BUNDLE_IDENTIFIER".to_string(),
                "com.example.x".to_string(),
            ),
        ],
        ..scratch_opts()
    };
    let s = resolve_one(opts);
    assert_eq!(s.get("PRODUCT_NAME").map(String::as_str), Some("Renamed"));
    assert_eq!(
        s.get("PRODUCT_BUNDLE_IDENTIFIER").map(String::as_str),
        Some("com.example.x")
    );
    let full = s
        .get("FULL_PRODUCT_NAME")
        .expect("FULL_PRODUCT_NAME present");
    assert!(full.starts_with("Renamed"), "FULL_PRODUCT_NAME = {full}");
}

#[test]
fn layers_extra_xcconfig_macos() {
    let opts = BuildSettingsOptions {
        xcconfig: Some(xcconfig_fixture("conditional-sdk")),
        ..scratch_opts()
    };
    let s = resolve_one(opts);
    assert_eq!(s.get("FOO").map(String::as_str), Some("macos"));
    assert_eq!(s.get("SWIFT_VERSION").map(String::as_str), Some("5.0"));
}

#[test]
fn layers_extra_xcconfig_iphoneos() {
    let opts = BuildSettingsOptions {
        sdk: "iphoneos".to_string(),
        xcconfig: Some(xcconfig_fixture("conditional-sdk")),
        ..scratch_opts()
    };
    let s = resolve_one(opts);
    assert_eq!(s.get("FOO").map(String::as_str), Some("ios_device"));
}

#[test]
fn the_extra_xcconfig_overrides_the_command_line_settings_it_shares() {
    // `xcodebuild -xcconfig Over.xcconfig FX_C=cli SWIFT_VERSION=5.9 FX_D=only`
    // on Xcode 27, with the file holding the two assignments below, resolves
    // `FX_C = cli fromxc`, `SWIFT_VERSION = 6.0` and `FX_D = only`: the file
    // sits above the command line, and its `$(inherited)` reads the
    // command-line value.
    let dir = ScratchDir::new("sweetpad-overlay").unwrap();
    let xcconfig = dir.join("Over.xcconfig");
    std::fs::write(
        &xcconfig,
        "FX_C = $(inherited) fromxc\nSWIFT_VERSION = 6.0\n",
    )
    .unwrap();
    let opts = BuildSettingsOptions {
        xcconfig: Some(xcconfig),
        overrides: vec![
            ("FX_C".to_string(), "cli".to_string()),
            ("SWIFT_VERSION".to_string(), "5.9".to_string()),
            ("FX_D".to_string(), "only".to_string()),
        ],
        ..scratch_opts()
    };
    let s = resolve_one(opts);
    assert_eq!(s.get("FX_C").map(String::as_str), Some("cli fromxc"));
    assert_eq!(s.get("SWIFT_VERSION").map(String::as_str), Some("6.0"));
    assert_eq!(s.get("FX_D").map(String::as_str), Some("only"));
}

#[test]
fn sdk_conditions_match_the_versioned_canonical_name() {
    // xcodebuild binds `[sdk=...]` conditionals against the resolved SDK's
    // canonical name (e.g. `macosx26.0`), so the ubiquitous trailing-star
    // form matches while a bare unversioned pattern does not — CocoaPods
    // writes `[sdk=iphoneos*]` precisely because `[sdk=iphoneos]` wouldn't
    // match a real (versioned) SDK.
    let dir = ScratchDir::new("sweetpad-sdkcond").unwrap();
    let xcconfig = dir.join("sdk-cond.xcconfig");
    std::fs::write(
        &xcconfig,
        "BARE_SDK_COND[sdk=macosx] = bare\nSTAR_SDK_COND[sdk=macosx*] = star\n",
    )
    .unwrap();
    let opts = BuildSettingsOptions {
        xcconfig: Some(xcconfig),
        ..scratch_opts()
    };
    let s = resolve_one(opts);
    assert_eq!(s.get("STAR_SDK_COND").map(String::as_str), Some("star"));
    assert_eq!(s.get("BARE_SDK_COND"), None);
}

#[test]
fn keys_projection_trims_output_to_requested_present_keys() {
    // Requesting a projection returns only the requested keys that resolved:
    // present keys keep their resolved values, an unknown requested key is
    // omitted (not inserted empty), and every non-requested key is dropped.
    let opts = BuildSettingsOptions {
        keys: Some(vec![
            "PRODUCT_NAME".to_string(),
            "MACOSX_DEPLOYMENT_TARGET".to_string(),
            "NOT_A_REAL_SETTING".to_string(),
        ]),
        ..scratch_opts()
    };
    let s = resolve_one(opts);
    assert_eq!(s.get("PRODUCT_NAME").map(String::as_str), Some("Scratch"));
    assert_eq!(
        s.get("MACOSX_DEPLOYMENT_TARGET").map(String::as_str),
        Some("12.0")
    );
    assert!(!s.contains_key("NOT_A_REAL_SETTING"));
    assert!(!s.contains_key("SWIFT_VERSION")); // present without projection
    assert_eq!(s.len(), 2);
}

#[test]
fn ui_test_bundle_nests_in_its_own_runner_app() {
    // UI-test bundles run inside their own XCTRunner app, not the host's
    // PlugIns — even though they author TEST_TARGET_NAME. Oracle:
    // tuist-fixtures/xcode-26.5.0/metadata/examples_xcode_generated_ios_app_
    // with_watchapp2/_per_target/App/WatchAppUITests__Debug.json reports
    // TARGET_BUILD_SUBPATH = /WatchAppUITests-Runner.app/PlugIns (the
    // unit-test sibling AppTests nests in /App.app/PlugIns).
    let opts = BuildSettingsOptions {
        project: Some(fixtures_root().join(
            "tuist-fixtures/xcode-26.5.0/raw/examples_xcode_generated_ios_app_with_watchapp2/App.xcodeproj",
        )),
        target: Some("WatchAppUITests".to_string()),
        configuration: "Debug".to_string(),
        sdk: "watchos".to_string(),
        arch: "arm64".to_string(),
        ..Default::default()
    };
    let s = resolve_one(opts);
    assert_eq!(
        s.get("TARGET_BUILD_SUBPATH").map(String::as_str),
        Some("/WatchAppUITests-Runner.app/PlugIns")
    );
}

#[test]
fn unknown_target_errors() {
    let opts = BuildSettingsOptions {
        target: Some("Nonexistent".to_string()),
        ..scratch_opts()
    };
    let err = resolve_build_settings(opts).unwrap_err();
    assert!(err.contains("no target named"), "err: {err}");
}

#[test]
fn destination_collapses_macos_archs() {
    // The collapsed arch is host-derived; pin it so the assertion holds on
    // non-Apple-Silicon hosts too (and to exercise the override itself).
    sweetpad_lib::project::set_host_override(sweetpad_lib::project::HostOverride {
        arch: Some("arm64".into()),
        ..Default::default()
    });
    // No destination on macOS reports the SDK's full standard arch list; a
    // bound macOS destination collapses ARCHS to the active arch — the
    // headline destination-aware behaviour.
    let no_dest = resolve_one(kingfisher_opts());
    assert_eq!(
        no_dest.get("ARCHS").map(String::as_str),
        Some("arm64 x86_64")
    );

    let opts = BuildSettingsOptions {
        destination: parse_destination_arg("platform=macOS"),
        ..kingfisher_opts()
    };
    let dest = resolve_one(opts);
    assert_eq!(dest.get("ARCHS").map(String::as_str), Some("arm64"));
}

#[test]
fn destination_supplies_platform() {
    // An `id=`-only simulator destination (the common IDE case) supplies the
    // SDK with no explicit `sdk`, and still resolves catalog-backed keys.
    let opts = BuildSettingsOptions {
        destination: parse_destination_arg("platform=iOS Simulator,id=ABC-123"),
        ..kingfisher_opts()
    };
    assert!(opts.destination.is_some(), "destination should parse");
    let s = resolve_one(opts);
    assert_eq!(
        s.get("PLATFORM_NAME").map(String::as_str),
        Some("iphonesimulator")
    );
    assert_eq!(
        s.get("WRAPPER_NAME").map(String::as_str),
        Some("Kingfisher.framework")
    );
}

#[test]
fn a_macos_app_without_a_team_signs_ad_hoc() {
    // `xcodebuild -showBuildSettings -scheme SweetpadCIMac` on Xcode 27, for
    // the CI fixture's macOS app, which sets no team and no identity and has
    // `CODE_SIGNING_ALLOWED = NO`: `CODE_SIGN_IDENTITY = -`, with or without
    // `-destination platform=macOS`, and the same with
    // `CODE_SIGNING_ALLOWED=YES` or `CODE_SIGN_STYLE=Manual`. A team is what
    // moves it: `DEVELOPMENT_TEAM=ABCDE12345` gives `Apple Development`.
    let project =
        fixtures_root().join("_synthetic-objectversion-110/project/SweetpadCIApp.xcodeproj");
    let set = |k: &str, v: &str| (k.to_string(), v.to_string());
    let cases = [
        (vec![], None, "-"),
        (vec![], Some("platform=macOS"), "-"),
        (vec![set("CODE_SIGNING_ALLOWED", "YES")], None, "-"),
        (vec![set("CODE_SIGN_STYLE", "Manual")], None, "-"),
        (
            vec![set("DEVELOPMENT_TEAM", "ABCDE12345")],
            None,
            "Apple Development",
        ),
        (
            vec![set("DEVELOPMENT_TEAM", "ABCDE12345")],
            Some("platform=macOS"),
            "Apple Development",
        ),
    ];
    for (overrides, destination, identity) in cases {
        let opts = BuildSettingsOptions {
            project: Some(project.clone()),
            scheme: Some("SweetpadCIMac".to_string()),
            configuration: "Debug".to_string(),
            destination: destination.and_then(parse_destination_arg),
            overrides: overrides.clone(),
            ..Default::default()
        };
        let s = resolve_one(opts);
        assert_eq!(
            s.get("CODE_SIGN_IDENTITY").map(String::as_str),
            Some(identity),
            "{overrides:?} {destination:?}"
        );
    }
}

#[test]
fn invalid_destination_is_rejected_at_parse() {
    // Each caller parses the destination string; an unknown platform yields
    // `None` (the CLI surfaced this as "invalid --destination").
    assert!(parse_destination_arg("platform=Android").is_none());
}

#[test]
fn scheme_code_coverage_forces_coverage_mapping() {
    // The Kingfisher scheme's TestAction has codeCoverageEnabled="YES";
    // xcodebuild forces CLANG_COVERAGE_MAPPING=YES on every buildable it
    // resolves for the scheme. Oracle: fixtures/kingfisher/xcode-26.5.0/
    // metadata/schemes/Kingfisher/build-settings/Debug__macOS.json reports
    // "CLANG_COVERAGE_MAPPING": "YES".
    let opts = BuildSettingsOptions {
        project: Some(kingfisher_proj()),
        scheme: Some("Kingfisher".to_string()),
        configuration: "Debug".to_string(),
        sdk: "macosx".to_string(),
        arch: "arm64".to_string(),
        destination: parse_destination_arg("platform=macOS"),
        ..Default::default()
    };
    let s = resolve_one(opts);
    assert_eq!(
        s.get("CLANG_COVERAGE_MAPPING").map(String::as_str),
        Some("YES")
    );
}

#[test]
fn scheme_build_excludes_test_only_entries() {
    // The "Alamofire macOS" scheme has a second BuildActionEntry for the
    // test bundle with buildForRunning="NO" (testing-only). xcodebuild's
    // -showBuildSettings (the build action) resolves only the framework
    // target. Oracle: fixtures/alamofire/xcode-26.5.0/metadata/schemes/
    // Alamofire macOS/build-settings/Debug__macOS.json contains a single
    // TARGET_NAME, "Alamofire macOS".
    let opts = BuildSettingsOptions {
        project: Some(fixtures_root().join("alamofire/xcode-26.5.0/raw/Alamofire.xcodeproj")),
        scheme: Some("Alamofire macOS".to_string()),
        configuration: "Debug".to_string(),
        sdk: "macosx".to_string(),
        arch: "arm64".to_string(),
        destination: parse_destination_arg("platform=macOS"),
        ..Default::default()
    };
    let out = resolve_build_settings(opts).unwrap();
    let targets: Vec<&str> = out.iter().map(|t| t.target.as_str()).collect();
    assert_eq!(targets, vec!["Alamofire macOS"]);
}

// ----- scheme discovery parity (autocreated / user / workspace-level) -------

/// A unique scratch dir under the OS temp dir containing a copy of the
/// synthetic `Scratch.xcodeproj` (one `Scratch` tool target, no scheme files).
/// The directory goes when the returned guard drops.
fn scratch_copy(tag: &str) -> (ScratchDir, PathBuf) {
    let root = ScratchDir::new(&format!("sweetpad-bs-{tag}")).unwrap();
    let proj = root.join("Scratch.xcodeproj");
    std::fs::create_dir_all(&proj).unwrap();
    std::fs::copy(
        scratch_proj().join("project.pbxproj"),
        proj.join("project.pbxproj"),
    )
    .unwrap();
    (root, proj)
}

/// A minimal `.xcscheme` whose BuildAction builds the `Scratch` target.
const SCRATCH_SCHEME_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Scheme LastUpgradeVersion="1640" version="1.7">
   <BuildAction parallelizeBuildables="YES" buildImplicitDependencies="YES">
      <BuildActionEntries>
         <BuildActionEntry buildForTesting="YES" buildForRunning="YES" buildForProfiling="YES" buildForArchiving="YES" buildForAnalyzing="YES">
            <BuildableReference
               BuildableIdentifier="primary"
               BlueprintIdentifier="14A71A1C6762522AADB33EF1"
               BuildableName="Scratch"
               BlueprintName="Scratch"
               ReferencedContainer="container:Scratch.xcodeproj">
            </BuildableReference>
         </BuildActionEntry>
      </BuildActionEntries>
   </BuildAction>
</Scheme>
"#;

fn write_scheme(dir: &PathBuf, name: &str) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join(format!("{name}.xcscheme")), SCRATCH_SCHEME_XML).unwrap();
}

/// [`SCRATCH_SCHEME_XML`] with a Launch action that runs the `Scratch` target.
fn running_scheme_xml() -> String {
    let launch = r#"   <LaunchAction buildConfiguration="Debug">
      <BuildableProductRunnable runnableDebuggingMode="0">
         <BuildableReference
            BuildableIdentifier="primary"
            BlueprintIdentifier="14A71A1C6762522AADB33EF1"
            BuildableName="Scratch"
            BlueprintName="Scratch"
            ReferencedContainer="container:Scratch.xcodeproj">
         </BuildableReference>
      </BuildableProductRunnable>
   </LaunchAction>
</Scheme>"#;
    SCRATCH_SCHEME_XML.replace("</Scheme>", launch)
}

fn write_running_scheme(dir: &PathBuf, name: &str) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join(format!("{name}.xcscheme")), running_scheme_xml()).unwrap();
}

#[test]
fn scheme_without_file_resolves_the_same_named_target() {
    // No `.xcscheme` exists anywhere — Xcode's autocreated per-target scheme.
    // xcodebuild resolves it as the same-named target; so do we.
    let (_root, proj) = scratch_copy("autocreated");
    let opts = BuildSettingsOptions {
        project: Some(proj),
        scheme: Some("Scratch".to_string()),
        configuration: "Debug".to_string(),
        sdk: "macosx".to_string(),
        arch: "arm64".to_string(),
        ..Default::default()
    };
    let s = resolve_one(opts);
    assert_eq!(s.get("PRODUCT_NAME").map(String::as_str), Some("Scratch"));
}

/// Autocreation is per target. On Xcode 27.0 this project, with a `Custom`
/// scheme that only builds `Scratch`, lists both `Custom` and `Scratch`, and
/// `xcodebuild -showBuildSettings -scheme Scratch` resolves.
#[test]
fn a_target_another_scheme_only_builds_keeps_its_autocreated_scheme() {
    let (_root, proj) = scratch_copy("schemes-exist");
    write_scheme(&proj.join("xcshareddata/xcschemes"), "Custom");
    let opts = BuildSettingsOptions {
        project: Some(proj),
        scheme: Some("Scratch".to_string()),
        configuration: "Debug".to_string(),
        sdk: "macosx".to_string(),
        arch: "arm64".to_string(),
        ..Default::default()
    };
    let s = resolve_one(opts);
    assert_eq!(s.get("PRODUCT_NAME").map(String::as_str), Some("Scratch"));
}

/// Once `Custom` runs `Scratch` in its Launch action, Xcode 27.0 lists
/// `Custom` alone and refuses `-scheme Scratch`.
#[test]
fn a_target_another_scheme_runs_has_no_autocreated_scheme() {
    let (_root, proj) = scratch_copy("scheme-runs");
    write_running_scheme(&proj.join("xcshareddata/xcschemes"), "Custom");
    let opts = BuildSettingsOptions {
        project: Some(proj),
        scheme: Some("Scratch".to_string()),
        configuration: "Debug".to_string(),
        sdk: "macosx".to_string(),
        arch: "arm64".to_string(),
        ..Default::default()
    };
    let err = resolve_build_settings(opts).unwrap_err();
    assert!(err.contains("does not contain a scheme"), "err: {err}");
}

/// A workspace listing the scratch project, with `scheme` written into the
/// workspace's own shared schemes by `write`.
fn scratch_workspace(tag: &str, write: fn(&PathBuf, &str)) -> (ScratchDir, PathBuf) {
    let (root, _proj) = scratch_copy(tag);
    let ws = root.join("W.xcworkspace");
    std::fs::create_dir_all(&ws).unwrap();
    std::fs::write(
        ws.join("contents.xcworkspacedata"),
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Workspace version = \"1.0\">\n   \
         <FileRef location = \"group:Scratch.xcodeproj\"></FileRef>\n</Workspace>\n",
    )
    .unwrap();
    write(&ws.join("xcshareddata/xcschemes"), "Custom");
    (root, ws)
}

fn workspace_scheme(ws: PathBuf, scheme: &str) -> BuildSettingsOptions {
    BuildSettingsOptions {
        workspace: Some(ws),
        scheme: Some(scheme.to_string()),
        configuration: "Debug".to_string(),
        sdk: "macosx".to_string(),
        arch: "arm64".to_string(),
        ..Default::default()
    }
}

/// A member's autocreated scheme survives a workspace scheme that only builds
/// its target, as in `xcodebuild -list -workspace` on Xcode 27.0, and
/// resolves.
#[test]
fn a_workspace_scheme_that_only_builds_a_member_target_keeps_its_scheme() {
    let (_root, ws) = scratch_workspace("ws-builds", write_scheme);
    assert_eq!(
        sweetpad_lib::workspace::open(&ws).unwrap().merged_schemes(),
        ["Custom", "Scratch"]
    );
    let s = resolve_one(workspace_scheme(ws, "Scratch"));
    assert_eq!(s.get("PRODUCT_NAME").map(String::as_str), Some("Scratch"));
}

/// A workspace scheme that runs a member target takes the place of the
/// target's autocreated scheme, in the listing and in resolution.
#[test]
fn a_workspace_scheme_that_runs_a_member_target_replaces_its_scheme() {
    let (_root, ws) = scratch_workspace("ws-runs", write_running_scheme);
    assert_eq!(
        sweetpad_lib::workspace::open(&ws).unwrap().merged_schemes(),
        ["Custom"]
    );
    let err = resolve_build_settings(workspace_scheme(ws, "Scratch")).unwrap_err();
    assert!(err.contains("does not contain a scheme"), "err: {err}");
}

/// A name the project doesn't list is refused as a scheme, the way
/// `xcodebuild -scheme Nonexistent` refuses it, even where every target
/// autocreates one.
#[test]
fn unknown_scheme_with_no_matching_target_errors() {
    let (_root, proj) = scratch_copy("unknown-scheme");
    let opts = BuildSettingsOptions {
        project: Some(proj),
        scheme: Some("Nonexistent".to_string()),
        configuration: "Debug".to_string(),
        sdk: "macosx".to_string(),
        arch: "arm64".to_string(),
        ..Default::default()
    };
    let err = resolve_build_settings(opts).unwrap_err();
    assert!(err.contains("does not contain a scheme"), "err: {err}");
}

/// A username whose `xcuserdata` is visible to scheme discovery on this host:
/// the account's name when there is one (discovery scopes to it), any fixed
/// name otherwise (no identity → every user dir is scanned).
fn visible_user() -> String {
    sweetpad_lib::host::user().unwrap_or_else(|| "tester".into())
}

#[test]
fn user_scheme_in_xcuserdata_resolves() {
    // A per-user (non-shared) scheme under `xcuserdata/<user>.xcuserdatad/`
    // resolves exactly like a shared one (xcodebuild accepts both).
    let (_root, proj) = scratch_copy("user-scheme");
    write_scheme(
        &proj.join(format!(
            "xcuserdata/{}.xcuserdatad/xcschemes",
            visible_user()
        )),
        "Custom",
    );
    let opts = BuildSettingsOptions {
        project: Some(proj),
        scheme: Some("Custom".to_string()),
        configuration: "Debug".to_string(),
        sdk: "macosx".to_string(),
        arch: "arm64".to_string(),
        ..Default::default()
    };
    let s = resolve_one(opts);
    assert_eq!(s.get("TARGET_NAME").map(String::as_str), Some("Scratch"));
}

/// A two-member workspace where `Broken.xcodeproj` owns the `Scratch` target
/// but attaches a malformed (present, unparseable) xcconfig to it, and
/// `Other.xcodeproj` is a healthy minimal project with an `Other` target.
/// Returns the scratch dir's guard and the `.xcworkspace` path; members are
/// listed broken-last so the healthy member is visited first.
fn workspace_with_broken_member(tag: &str) -> (ScratchDir, PathBuf) {
    let root = ScratchDir::new(&format!("sweetpad-bs-broken-{tag}")).unwrap();

    // Healthy member: one `Other` tool target, Debug-only.
    let other = root.join("Other.xcodeproj");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(
        other.join("project.pbxproj"),
        "// !$*UTF8*$!\n{\n\tarchiveVersion = 1;\n\tobjects = {\n\
         \t\tPROJ = { isa = PBXProject; buildConfigurationList = PLIST; mainGroup = MAIN; targets = (OTHER); };\n\
         \t\tMAIN = { isa = PBXGroup; sourceTree = \"<group>\"; children = (); };\n\
         \t\tPLIST = { isa = XCConfigurationList; buildConfigurations = (PDBG); };\n\
         \t\tPDBG = { isa = XCBuildConfiguration; name = Debug; buildSettings = { SDKROOT = macosx; }; };\n\
         \t\tOTHER = { isa = PBXNativeTarget; name = Other; productType = \"com.apple.product-type.tool\"; };\n\
         \t};\n\trootObject = PROJ;\n}\n",
    )
    .unwrap();

    // Broken member: the Scratch fixture with a baseConfigurationReference to
    // an EXISTING but malformed xcconfig on the target's Debug config (same
    // injection points as the missing-xcconfig regression test).
    let broken = root.join("Broken.xcodeproj");
    std::fs::create_dir_all(&broken).unwrap();
    let pbxproj = std::fs::read_to_string(scratch_proj().join("project.pbxproj"))
        .unwrap()
        .replace(
            "F08EA8A9D109525AA300CBE6 = {",
            "F08EA8A9D109525AA300CBE6 = { baseConfigurationReference = AAA0000000000000000000AA;",
        )
        .replace(
            "9D45771675EE5736A477EF39 = {",
            "AAA0000000000000000000AA = {isa = PBXFileReference; lastKnownFileType = text.xcconfig; path = Broken.xcconfig; sourceTree = \"<group>\"; };\n        9D45771675EE5736A477EF39 = {",
        );
    std::fs::write(broken.join("project.pbxproj"), pbxproj).unwrap();
    std::fs::write(root.join("Broken.xcconfig"), "THIS IS NOT AN XCCONFIG\n").unwrap();

    let ws = root.join("Test.xcworkspace");
    std::fs::create_dir_all(&ws).unwrap();
    std::fs::write(
        ws.join("contents.xcworkspacedata"),
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Workspace version=\"1.0\">\n  <FileRef location=\"group:Other.xcodeproj\"/>\n  <FileRef location=\"group:Broken.xcodeproj\"/>\n</Workspace>\n",
    )
    .unwrap();
    (root, ws)
}

#[test]
fn workspace_member_with_malformed_xcconfig_surfaces_the_real_error() {
    // The target lives in the broken member: the parse failure must surface,
    // tagged with the member project's path — not be swallowed into a
    // misleading "no target matched".
    let (_root, ws) = workspace_with_broken_member("hit");
    let opts = BuildSettingsOptions {
        workspace: Some(ws),
        target: Some("Scratch".to_string()),
        configuration: "Debug".to_string(),
        sdk: "macosx".to_string(),
        arch: "arm64".to_string(),
        ..Default::default()
    };
    let err = resolve_build_settings(opts).unwrap_err();
    assert!(
        err.contains("Broken.xcodeproj") && err.contains("xcconfig"),
        "the error must name the broken member and the xcconfig: {err}"
    );
    assert!(
        !err.contains("no target matched"),
        "a broken member must not masquerade as a target miss: {err}"
    );
}

#[test]
fn workspace_broken_member_without_the_target_is_still_skipped() {
    // The queried target lives in the healthy member; the broken member is a
    // lookup miss for it (the malformed xcconfig is never even loaded), so
    // resolution succeeds. And a target that exists nowhere keeps the
    // "no target matched" wording.
    let (_root, ws) = workspace_with_broken_member("skip");
    let opts = BuildSettingsOptions {
        workspace: Some(ws.clone()),
        target: Some("Other".to_string()),
        configuration: "Debug".to_string(),
        sdk: "macosx".to_string(),
        arch: "arm64".to_string(),
        ..Default::default()
    };
    let s = resolve_one(opts);
    assert_eq!(s.get("TARGET_NAME").map(String::as_str), Some("Other"));

    let opts = BuildSettingsOptions {
        workspace: Some(ws),
        target: Some("Nowhere".to_string()),
        configuration: "Debug".to_string(),
        sdk: "macosx".to_string(),
        arch: "arm64".to_string(),
        ..Default::default()
    };
    let err = resolve_build_settings(opts).unwrap_err();
    assert!(err.contains("no target matched"), "err: {err}");
}

#[test]
fn workspace_level_scheme_resolves() {
    // A scheme stored in the workspace bundle's own `xcshareddata/xcschemes/`
    // (not in any member project) — its buildables dispatch to the member
    // project named by `ReferencedContainer`.
    let (root, _proj) = scratch_copy("ws-scheme");
    let ws = root.join("Test.xcworkspace");
    std::fs::create_dir_all(&ws).unwrap();
    std::fs::write(
        ws.join("contents.xcworkspacedata"),
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Workspace version=\"1.0\">\n  <FileRef location=\"group:Scratch.xcodeproj\"/>\n</Workspace>\n",
    )
    .unwrap();
    write_scheme(&ws.join("xcshareddata/xcschemes"), "WsScheme");

    let opts = BuildSettingsOptions {
        workspace: Some(ws),
        scheme: Some("WsScheme".to_string()),
        configuration: "Debug".to_string(),
        sdk: "macosx".to_string(),
        arch: "arm64".to_string(),
        ..Default::default()
    };
    let s = resolve_one(opts);
    assert_eq!(s.get("TARGET_NAME").map(String::as_str), Some("Scratch"));
}

#[test]
fn workspace_user_scheme_naming_a_renamed_target_resolves() {
    // Regression for issue #344: a private workspace scheme saved before its
    // target was renamed still calls it `OldName`. xcodebuild resolves the
    // buildable by its BlueprintIdentifier and builds `Scratch`, so the
    // resolver must too rather than fail with "no target matched scheme".
    let scheme =
        SCRATCH_SCHEME_XML.replace("BlueprintName=\"Scratch\"", "BlueprintName=\"OldName\"");
    let s = resolve_private_workspace_scheme("ws-stale-name", &scheme);
    assert_eq!(s.get("TARGET_NAME").map(String::as_str), Some("Scratch"));
}

#[test]
fn workspace_user_scheme_naming_its_project_in_another_case_resolves() {
    // Issue #344: `container:scratch.xcodeproj` names `Scratch.xcodeproj` on a
    // case-insensitive volume, and xcodebuild builds the scheme's `Scratch`.
    let scheme =
        SCRATCH_SCHEME_XML.replace("container:Scratch.xcodeproj", "container:scratch.xcodeproj");
    let s = resolve_private_workspace_scheme("ws-container-case", &scheme);
    assert_eq!(s.get("TARGET_NAME").map(String::as_str), Some("Scratch"));
}

#[test]
fn workspace_user_scheme_running_what_its_build_action_leaves_out_resolves() {
    // Issue #344: xcodebuild builds the Run action's target for a run even
    // when the Build action has no entries, or lists the target with
    // `buildForRunning="NO"`.
    let running = running_scheme_xml();
    let start = running.find("<BuildActionEntries>").unwrap() + "<BuildActionEntries>".len();
    let end = running.find("</BuildActionEntries>").unwrap();
    let empty = format!("{}{}", &running[..start], &running[end..]);
    let s = resolve_private_workspace_scheme("ws-empty-build-action", &empty);
    assert_eq!(s.get("TARGET_NAME").map(String::as_str), Some("Scratch"));

    let not_for_running = running.replacen("buildForRunning=\"YES\"", "buildForRunning=\"NO\"", 1);
    let s = resolve_private_workspace_scheme("ws-not-for-running", &not_for_running);
    assert_eq!(s.get("TARGET_NAME").map(String::as_str), Some("Scratch"));
}

#[test]
fn a_scheme_whose_unnamed_reference_names_no_target_says_so() {
    // Issue #387: Xcode 27 can save a reference without its BlueprintName.
    // When its ID names no target either, xcodebuild refuses the scheme, and
    // the error names the ID rather than a generic "no target matched".
    let (_root, proj) = scratch_copy("unnamed-dangling");
    let dir = proj.join("xcshareddata/xcschemes");
    std::fs::create_dir_all(&dir).unwrap();
    let scheme = SCRATCH_SCHEME_XML
        .replace(
            "BlueprintIdentifier=\"14A71A1C6762522AADB33EF1\"",
            "BlueprintIdentifier=\"000000000000000000000000\"",
        )
        .replace("BlueprintName=\"Scratch\"", "");
    std::fs::write(dir.join("Dangling.xcscheme"), scheme).unwrap();
    let opts = BuildSettingsOptions {
        project: Some(proj),
        scheme: Some("Dangling".to_string()),
        configuration: "Debug".to_string(),
        sdk: "macosx".to_string(),
        arch: "arm64".to_string(),
        ..Default::default()
    };
    let err = resolve_build_settings(opts).unwrap_err();
    assert_eq!(
        err,
        "scheme Dangling references target ID 000000000000000000000000, which isn't in Scratch.xcodeproj"
    );
}

/// Resolve `scheme_xml`, saved as the current user's `Private` scheme in a
/// workspace whose single member is a copy of the Scratch project.
fn resolve_private_workspace_scheme(tag: &str, scheme_xml: &str) -> BTreeMap<String, String> {
    let (root, _proj) = scratch_copy(tag);
    let ws = root.join("Test.xcworkspace");
    std::fs::create_dir_all(&ws).unwrap();
    std::fs::write(
        ws.join("contents.xcworkspacedata"),
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Workspace version=\"1.0\">\n  <FileRef location=\"group:Scratch.xcodeproj\"/>\n</Workspace>\n",
    )
    .unwrap();
    let dir = ws.join(format!(
        "xcuserdata/{}.xcuserdatad/xcschemes",
        visible_user()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Private.xcscheme"), scheme_xml).unwrap();

    resolve_one(BuildSettingsOptions {
        workspace: Some(ws),
        scheme: Some("Private".to_string()),
        configuration: "Debug".to_string(),
        sdk: "macosx".to_string(),
        arch: "arm64".to_string(),
        ..Default::default()
    })
}

/// A workspace whose single member project is nested two directories below it
/// (`<root>/Modules/App/Scratch.xcodeproj`) — the layout that defeats
/// `find_derived_data_container`'s parent/grandparent search. Named `Apps`,
/// distinct from the member `Scratch`, so the keyed container is unambiguous.
/// Returns the scratch dir's guard with the workspace.
fn nested_member_workspace(tag: &str) -> (ScratchDir, PathBuf) {
    let root = ScratchDir::new(&format!("sweetpad-bs-nested-{tag}")).unwrap();
    let proj = root.join("Modules/App/Scratch.xcodeproj");
    std::fs::create_dir_all(&proj).unwrap();
    std::fs::copy(
        scratch_proj().join("project.pbxproj"),
        proj.join("project.pbxproj"),
    )
    .unwrap();
    let ws = root.join("Apps.xcworkspace");
    std::fs::create_dir_all(&ws).unwrap();
    std::fs::write(
        ws.join("contents.xcworkspacedata"),
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Workspace version=\"1.0\">\n  <FileRef location=\"group:Modules/App/Scratch.xcodeproj\"/>\n</Workspace>\n",
    )
    .unwrap();
    (root, ws)
}

#[test]
fn workspace_keys_derived_data_by_the_workspace_not_a_nested_member() {
    // Regression for issue #265. With the member project nested two dirs below
    // the workspace, container inference (`find_derived_data_container`, which
    // only sniffs the project's parent + grandparent) can't see
    // `Apps.xcworkspace`. The resolver must nonetheless key BUILD_DIR under the
    // container Xcode opened — the workspace (`Apps-<hash>`) — not the member
    // project (`Scratch-<hash>`), so the path matches where xcodebuild writes
    // the .app.
    let (_root, ws) = nested_member_workspace("derived-data");
    let opts = BuildSettingsOptions {
        workspace: Some(ws.clone()),
        target: Some("Scratch".to_string()),
        configuration: "Debug".to_string(),
        sdk: "macosx".to_string(),
        arch: "arm64".to_string(),
        ..Default::default()
    };
    let s = resolve_one(opts);
    let build_dir = s.get("BUILD_DIR").expect("BUILD_DIR present");

    // Keyed the way xcodebuild keys it: by the hash of the container's
    // standardized path.
    let hash = sweetpad_lib::derived_data::container_hash(&ws);
    let expected = format!("/DerivedData/Apps-{hash}/Build/Products");
    assert!(
        build_dir.ends_with(&expected),
        "BUILD_DIR must be keyed under the workspace container Apps-{hash}; got {build_dir}"
    );
    assert!(
        !build_dir.contains("/DerivedData/Scratch-"),
        "BUILD_DIR must not be keyed under the nested member project (issue #265): {build_dir}"
    );
}

#[test]
fn a_project_with_its_workspace_picks_the_member_to_resolve_in() {
    let (root, ws) = nested_member_workspace("picked-member");
    let member = |name: &str, product: &str| {
        let proj = root.join(format!("{name}/Scratch.xcodeproj"));
        std::fs::create_dir_all(&proj).unwrap();
        let pbxproj = std::fs::read_to_string(scratch_proj().join("project.pbxproj")).unwrap();
        let pbxproj = pbxproj.replace(
            "buildSettings = {",
            &format!("buildSettings = {{ PICKED_MEMBER = {product};"),
        );
        std::fs::write(proj.join("project.pbxproj"), pbxproj).unwrap();
        proj
    };
    let (_first, second) = (member("First", "first"), member("Second", "second"));
    std::fs::write(
        ws.join("contents.xcworkspacedata"),
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Workspace version=\"1.0\">\n  <FileRef location=\"group:First/Scratch.xcodeproj\"/>\n  <FileRef location=\"group:Second/Scratch.xcodeproj\"/>\n</Workspace>\n",
    )
    .unwrap();
    let options = |project: Option<PathBuf>| BuildSettingsOptions {
        project,
        workspace: Some(ws.clone()),
        target: Some("Scratch".to_string()),
        configuration: "Debug".to_string(),
        sdk: "macosx".to_string(),
        arch: "arm64".to_string(),
        ..Default::default()
    };
    assert_eq!(resolve_one(options(None))["PICKED_MEMBER"], "first");

    let settings = resolve_one(options(Some(second)));
    assert_eq!(settings["PICKED_MEMBER"], "second");
    // The products are still those of the workspace's build
    let hash = sweetpad_lib::derived_data::container_hash(&ws);
    assert!(settings["BUILD_DIR"].ends_with(&format!("/DerivedData/Apps-{hash}/Build/Products")));
}

/// A bare `.xcodeproj` nested one directory below an UNRELATED project's
/// `.xcworkspace` that does not reference it (`<root>/foreign.xcworkspace` +
/// `<root>/app/Scratch.xcodeproj`). The workspace's basename differs from the
/// project so a wrongly-adopted container is unambiguous. Returns the scratch
/// dir's guard with the project.
fn foreign_workspace_over_bare_project(tag: &str) -> (ScratchDir, PathBuf) {
    let root = ScratchDir::new(&format!("sweetpad-bs-foreign-{tag}")).unwrap();
    // An unrelated workspace one directory above, referencing some OTHER
    // project — never this one.
    let ws = root.join("foreign.xcworkspace");
    std::fs::create_dir_all(&ws).unwrap();
    std::fs::write(
        ws.join("contents.xcworkspacedata"),
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Workspace version=\"1.0\">\n  <FileRef location=\"group:Other.xcodeproj\"/>\n</Workspace>\n",
    )
    .unwrap();
    let proj = root.join("app/Scratch.xcodeproj");
    std::fs::create_dir_all(&proj).unwrap();
    std::fs::copy(
        scratch_proj().join("project.pbxproj"),
        proj.join("project.pbxproj"),
    )
    .unwrap();
    (root, proj)
}

#[test]
fn bare_project_under_foreign_workspace_keys_derived_data_by_itself() {
    // Regression: `sweetpad app run` on a project scaffolded under an unrelated
    // `.xcworkspace` resolved BUILD_DIR into the FOREIGN workspace's DerivedData
    // folder, so the build (keyed `-project`, by the project) and the install
    // (keyed by the resolver) disagreed and the .app was "not found".
    // `find_derived_data_container` must require workspace membership.
    let (_root, proj) = foreign_workspace_over_bare_project("derived-data");
    let opts = BuildSettingsOptions {
        project: Some(proj.clone()),
        target: Some("Scratch".to_string()),
        configuration: "Debug".to_string(),
        sdk: "macosx".to_string(),
        arch: "arm64".to_string(),
        ..Default::default()
    };
    let s = resolve_one(opts);
    let build_dir = s.get("BUILD_DIR").expect("BUILD_DIR present");

    // Keyed by the project itself (the hash of its standardized path), exactly
    // as xcodebuild keys a bare `-project` build.
    let hash = sweetpad_lib::derived_data::container_hash(&proj);
    let expected = format!("/DerivedData/Scratch-{hash}/Build/Products");
    assert!(
        build_dir.ends_with(&expected),
        "BUILD_DIR must be keyed under the project itself (Scratch-{hash}); got {build_dir}"
    );
    assert!(
        !build_dir.contains("/DerivedData/foreign-"),
        "BUILD_DIR must not be keyed under the unrelated workspace: {build_dir}"
    );
}

/// A native macOS target that inherits an iOS-family Base SDK but explicitly
/// opts out of Mac Catalyst, resolved for a macOS destination. Regression for
/// the misdetection fixed in #264: an explicit `SUPPORTS_MACCATALYST = NO` must
/// win over the iOS-family `SDKROOT` heuristic, so the resolver agrees with
/// xcodebuild — native macOS (IS_MACCATALYST=NO), not Catalyst (which would
/// wrongly yield a `-maccatalyst` build dir Xcode never writes).
#[test]
fn native_macos_target_opting_out_of_catalyst_is_not_catalyst() {
    let dir = ScratchDir::new("sweetpad-catalyst").unwrap();
    // The report's shape: a project-wide iOS-family Base SDK, but the target is
    // a native macOS app that does NOT support Mac Catalyst.
    let xcconfig = dir.join("catalyst.xcconfig");
    std::fs::write(&xcconfig, "SDKROOT = iphoneos\nSUPPORTS_MACCATALYST = NO\n").unwrap();
    let opts = BuildSettingsOptions {
        // A macOS run destination binds the macosx SDK — the trigger for
        // Catalyst detection.
        destination: parse_destination_arg("platform=macOS"),
        xcconfig: Some(xcconfig),
        ..scratch_opts()
    };
    let s = resolve_one(opts);
    assert_eq!(
        s.get("IS_MACCATALYST").map(String::as_str),
        Some("NO"),
        "explicit SUPPORTS_MACCATALYST=NO must beat the iOS-family SDKROOT (issue #264)"
    );
    assert_ne!(
        s.get("EFFECTIVE_PLATFORM_NAME").map(String::as_str),
        Some("-maccatalyst"),
        "a native macOS target must not get the -maccatalyst build dir"
    );
}
