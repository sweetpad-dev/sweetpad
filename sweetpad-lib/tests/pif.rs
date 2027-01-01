//! The PIF emitter against `xcodebuild -dumpPIF`.
//!
//! Each case pairs a workspace or project with the PIF Xcode 27 dumped for it,
//! the absolute directory it sat in rewritten to a placeholder. GUIDs are
//! compared as they are: the emitter derives them the way Xcode does. The
//! comparison leaves out what doesn't come from the project:
//!
//! - SwiftPM package projects, which come from SwiftPM itself (its
//!   `dump-pif`), not from the emitter.
//! - Signatures, Xcode's cache keys, compared as the object each one names.
//! - The order of build files inside a phase, which has no build meaning and
//!   where Xcode's placement of a synchronized folder's files is unresolved.
//! - `provisioningStyle`, which Xcode's signing model decides when
//!   `CODE_SIGN_STYLE` is unset; Swift Build reads the setting itself
//!   whenever it is set.
//!
//! What remains is counted, and each case may not exceed its baseline: a
//! change that lowers a count should lower the baseline with it. The
//! leftovers are Xcode's random GUIDs and the build-rule names it takes from
//! file-type display names.
//!
//! The probe and Linux fixtures live in `ci/`. The corpus cases run only where
//! `corpus/` is checked out; their dumps are in `fixtures/_pif/xcode-27.0.0/`.
//! Refresh a dump with `xcodebuild -dumpPIF <out.json> -project <xcodeproj>`
//! (or `-workspace`), then drop the package objects and rewrite the directory.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;
use sweetpad_lib::project::standardize;
use sweetpad_lib::workspace_pif::pif;

fn lib_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The recorded legacy-watch dumps describe the pinned upstream projects.
/// Build coverage applies explicit watch migrations in the live corpus. Read
/// pristine Git archives for these snapshots without reverting those fixtures
/// or replacing their original native golden coverage.
struct TemporaryFixture(PathBuf);

impl TemporaryFixture {
    fn empty(prefix: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "{prefix}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        Self(root)
    }

    fn probe() -> Self {
        // Copy files as a fresh Git checkout does: empty directories do not
        // survive. Reconstruct the empty group captured in both native dumps
        // without adding a placeholder resource or mutating the source tree.
        fn copy_files(from: &Path, to: &Path) {
            if from.is_dir() {
                for entry in fs::read_dir(from).unwrap() {
                    let entry = entry.unwrap();
                    copy_files(&entry.path(), &to.join(entry.file_name()));
                }
            } else {
                fs::create_dir_all(to.parent().unwrap()).unwrap();
                fs::copy(from, to).unwrap();
            }
        }
        let fixture = Self::empty("sweetpad-pif-probe");
        copy_files(&lib_dir().join("ci/fixture-pif-probe"), &fixture.0);
        fs::create_dir_all(fixture.0.join("Probe/Synced/EmptyDir")).unwrap();
        fixture
    }

    fn new(corpus: &Path) -> Self {
        let pristine = Self::empty("sweetpad-pristine-pif");
        for (repository, subtrees) in [
            ("kingfisher", vec![]),
            ("alamofire", vec![]),
            (
                "tuist-fixtures",
                vec![
                    "examples/xcode/generated_ios_app_with_watchapp2",
                    "examples/xcode/generated_ios_app_with_static_libraries",
                ],
            ),
        ] {
            let source = corpus.join(repository);
            if !source.join(".git").exists() {
                continue;
            }
            let destination = pristine.0.join(repository);
            fs::create_dir_all(&destination).unwrap();
            let mut command = Command::new("git");
            command
                .arg("-C")
                .arg(&source)
                .args(["archive", "--format=tar", "HEAD"]);
            command.args(&subtrees);
            let mut archive = command.stdout(Stdio::piped()).spawn().unwrap();
            let status = Command::new("tar")
                .args(["-x", "-C"])
                .arg(&destination)
                .stdin(archive.stdout.take().unwrap())
                .status()
                .unwrap();
            assert!(
                archive.wait().unwrap().success() && status.success(),
                "could not read pinned {repository} sources"
            );
            // Tuist's generated project containers are ignored by Git. Copy
            // those containers, then undo only their recorded fixture patches.
            for subtree in subtrees {
                copy_generated_containers(&source.join(subtree), &destination.join(subtree));
            }
            if repository == "tuist-fixtures" {
                for patch in [
                    "tuist-single-target-watch.patch",
                    "tuist-static-tests-info-plist.patch",
                    "tuist-static-tests-module-search.patch",
                ] {
                    restore_project_metadata(&destination, patch);
                }
            }
        }
        pristine
    }
}

fn restore_project_metadata(destination: &Path, patch: &str) {
    let patch_path = lib_dir().join("ci/patches").join(patch);
    let text = fs::read_to_string(&patch_path).unwrap();
    if !text
        .lines()
        .filter_map(|line| line.strip_prefix("+++ b/"))
        .filter(|path| path.ends_with(".pbxproj"))
        .any(|path| destination.join(path).is_file())
    {
        return;
    }
    let run = |flags: &[&str]| {
        Command::new("git")
            .arg("-C")
            .arg(destination)
            .args(["apply", "--include=*.pbxproj"])
            .args(flags)
            .arg(&patch_path)
            .output()
            .unwrap()
            .status
            .success()
    };
    if run(&["--reverse", "--check"]) {
        assert!(
            run(&["--reverse"]),
            "could not restore original generated project metadata"
        );
    } else {
        assert!(
            run(&["--check"]),
            "generated project does not match the original or recorded patch: {patch}"
        );
    }
}

fn copy_generated_containers(source: &Path, destination: &Path) {
    if !source.is_dir() {
        return;
    }
    for entry in fs::read_dir(source).unwrap() {
        let path = entry.unwrap().path();
        let target = destination.join(path.file_name().unwrap());
        if path.file_name().is_some_and(|s| s == "Derived") && !target.exists() {
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            assert!(
                Command::new("cp")
                    .arg("-R")
                    .arg(&path)
                    .arg(target)
                    .status()
                    .unwrap()
                    .success()
            );
        } else if path
            .extension()
            .is_some_and(|s| s == "xcodeproj" || s == "xcworkspace")
        {
            if !target.exists() {
                fs::create_dir_all(target.parent().unwrap()).unwrap();
                assert!(
                    Command::new("cp")
                        .arg("-R")
                        .arg(&path)
                        .arg(target)
                        .status()
                        .unwrap()
                        .success()
                );
            }
        } else if path.is_dir() && !path.file_name().unwrap().to_string_lossy().starts_with('.') {
            copy_generated_containers(&path, &target);
        }
    }
}

impl Drop for TemporaryFixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Every difference between the emitted PIF for `container` and the dump,
/// once `placeholder` in the dump is `root` again.
fn differences(container: &Path, dump: &Path, placeholder: &str, root: &Path) -> Vec<String> {
    let root = standardize(root);
    let text = fs::read_to_string(dump)
        .unwrap()
        .replace(placeholder, &root.to_string_lossy());
    let expected: Vec<Value> = serde_json::from_str(&text).unwrap();
    let emitted = pif(container).unwrap();
    let expected = Objects::of(&expected);
    let emitted = Objects::of(&emitted);
    let mut out = Vec::new();
    for (key, contents) in &expected.objects {
        match emitted.objects.get(key) {
            Some(ours) => Diff {
                ours: &emitted,
                theirs: &expected,
                out: &mut out,
            }
            .compare(ours, contents, key),
            None => out.push(format!("{key}: missing")),
        }
    }
    for key in emitted.objects.keys() {
        if !expected.objects.contains_key(key) {
            out.push(format!("{key}: not in the dump"));
        }
    }
    out.sort();
    out
}

/// A PIF's objects by type and GUID, without SwiftPM packages, and the
/// object each signature names.
struct Objects {
    objects: HashMap<String, Value>,
    signatures: HashMap<String, String>,
}

impl Objects {
    fn of(pif: &[Value]) -> Self {
        let mut objects = HashMap::new();
        let mut signatures = HashMap::new();
        let mut packages: Vec<String> = Vec::new();
        for object in pif {
            let kind = object["type"].as_str().unwrap_or_default();
            let guid = object["contents"]["guid"].as_str().unwrap_or_default();
            let signature = object["signature"].as_str().unwrap_or_default();
            if kind == "project" && guid.starts_with("PACKAGE") {
                packages.push(signature.to_string());
                packages.extend(
                    object["contents"]["targets"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|s| s.as_str().map(str::to_string)),
                );
                continue;
            }
            let key = if kind == "workspace" {
                "workspace".to_string()
            } else {
                format!("{kind}:{guid}")
            };
            signatures.insert(signature.to_string(), key.clone());
            objects.insert(key, object["contents"].clone());
        }
        for signature in &packages {
            if let Some(key) = signatures.remove(signature) {
                objects.remove(&key);
            }
        }
        Self {
            objects,
            signatures,
        }
    }

    fn named(&self, signatures: &[Value]) -> Vec<String> {
        signatures
            .iter()
            .filter_map(|s| self.signatures.get(s.as_str()?).cloned())
            .collect()
    }
}

struct Diff<'a> {
    ours: &'a Objects,
    theirs: &'a Objects,
    out: &'a mut Vec<String>,
}

impl Diff<'_> {
    fn compare(&mut self, ours: &Value, theirs: &Value, at: &str) {
        match (ours, theirs) {
            (Value::Object(a), Value::Object(b)) => {
                for (key, value) in b {
                    let path = format!("{at}.{key}");
                    match a.get(key) {
                        Some(mine) => self.compare(mine, value, &path),
                        None => self.out.push(format!("{path}: missing")),
                    }
                }
                for key in a.keys().filter(|k| !b.contains_key(*k)) {
                    self.out.push(format!("{at}.{key}: not in the dump"));
                }
            }
            (Value::Array(a), Value::Array(b)) => self.compare_lists(a, b, at),
            _ if at.ends_with(".provisioningStyle") => {}
            _ if ours != theirs => self.out.push(format!("{at}: {ours} != {theirs}")),
            _ => {}
        }
    }

    /// Lists of objects with GUIDs pair up by GUID; `projects` and `targets`
    /// list signatures, compared as the objects they name.
    fn compare_lists(&mut self, a: &[Value], b: &[Value], at: &str) {
        let field = at.rsplit('.').next().unwrap_or_default();
        if field == "projects" || field == "targets" {
            let (mine, dumped) = (self.ours.named(a), self.theirs.named(b));
            if mine != dumped {
                self.out.push(format!("{at}: {mine:?} != {dumped:?}"));
            }
            return;
        }
        let (Some(mine), Some(dumped)) = (by_guid(a), by_guid(b)) else {
            if a.len() == b.len() {
                for (i, (mine, dumped)) in a.iter().zip(b).enumerate() {
                    self.compare(mine, dumped, &format!("{at}[{i}]"));
                }
            } else {
                self.out.push(format!("{at}: {a:?} != {b:?}"));
            }
            return;
        };
        let mine_map: HashMap<&str, &Value> = mine.iter().copied().collect();
        let dumped_map: HashMap<&str, &Value> = dumped.iter().copied().collect();
        for (guid, value) in &dumped {
            match mine_map.get(guid) {
                Some(m) => self.compare(m, value, &format!("{at}[{guid}]")),
                None => self.out.push(format!("{at}[{guid}]: missing")),
            }
        }
        for (guid, _) in mine.iter().filter(|(g, _)| !dumped_map.contains_key(g)) {
            self.out.push(format!("{at}[{guid}]: not in the dump"));
        }
        let shared = |list: &[(&str, &Value)], other: &HashMap<&str, &Value>| -> Vec<String> {
            list.iter()
                .filter(|(g, _)| other.contains_key(g))
                .map(|(g, _)| (*g).to_string())
                .collect()
        };
        if field != "buildFiles" && shared(&mine, &dumped_map) != shared(&dumped, &mine_map) {
            self.out.push(format!("{at}: order"));
        }
    }
}

fn by_guid(items: &[Value]) -> Option<Vec<(&str, &Value)>> {
    items
        .iter()
        .map(|v| Some((v.get("guid")?.as_str()?, v)))
        .collect()
}

/// Checks each case's differences against its baseline, reporting every
/// case over it before failing.
fn assert_within(cases: &[(String, Vec<String>, usize)]) {
    let mut over = Vec::new();
    for (name, differences, baseline) in cases {
        if differences.len() > *baseline {
            over.push(format!(
                "{name}: {} differences from xcodebuild -dumpPIF, baseline {baseline}:\n{}",
                differences.len(),
                differences.join("\n")
            ));
        } else if differences.len() < *baseline {
            eprintln!(
                "{name}: {} differences, below the baseline of {baseline}",
                differences.len()
            );
        }
    }
    assert!(over.is_empty(), "{}", over.join("\n\n"));
}

#[test]
fn linux_fixture_matches_xcodebuild_dump() {
    let dir = lib_dir().join("ci/fixture-linux");
    let found = differences(
        &dir.join("LinuxApp.xcodeproj"),
        &dir.join("LinuxApp.dumpPIF.json"),
        "$(FIXTURE_DIR)",
        &dir,
    );
    assert_within(&[("fixture-linux".into(), found, 0)]);
}

/// A resource's on-demand resource tags, which Xcode sorts.
#[test]
fn resources_keep_their_asset_tags() {
    let dir = lib_dir().join("ci/fixture-asset-tags");
    let found = differences(
        &dir.join("Tags.xcodeproj"),
        &dir.join("Tags.dumpPIF.json"),
        "$(FIXTURE_DIR)",
        &dir,
    );
    assert_within(&[("fixture-asset-tags".into(), found, 0)]);
}

/// A workspace that lists a project no longer on disk builds the rest, and
/// says which one is gone.
#[test]
fn a_workspace_member_that_isnt_there_is_left_out_and_named() {
    let fixture = TemporaryFixture::empty("sweetpad-missing-member");
    let source = lib_dir().join("ci/fixture-name-collision");
    for file in [
        "W.xcworkspace/contents.xcworkspacedata",
        "A/A.xcodeproj/project.pbxproj",
    ] {
        let to = fixture.0.join(file);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::copy(source.join(file), to).unwrap();
    }
    let workspace = fixture.0.join("W.xcworkspace");
    let missing = sweetpad_lib::workspace_pif::missing_members(&workspace).unwrap();
    assert_eq!(missing.len(), 1);
    assert!(missing[0].ends_with("B/B.xcodeproj"), "{missing:?}");
    let emitted = pif(&workspace).unwrap();
    assert_eq!(emitted.iter().filter(|o| o["type"] == "project").count(), 1);
}

/// Every combination of `ATTRIBUTES` that decides an intent definition's
/// class generation, against Xcode's dump.
#[test]
fn intent_definitions_generate_classes_as_their_attributes_say() {
    let dir = lib_dir().join("ci/fixture-intents");
    let found = differences(
        &dir.join("Intents.xcodeproj"),
        &dir.join("Intents.dumpPIF.json"),
        "$(FIXTURE_DIR)",
        &dir,
    );
    assert_within(&[("fixture-intents".into(), found, 0)]);
}

/// An exception set names items. Xcode 27.3 compiles `Core/Model.swift` when the
/// set names `Core`, unless `explicitFolders` makes that folder an item.
#[test]
fn an_exception_naming_an_ordinary_folder_leaves_its_files_in() {
    let sources = |explicit: &str| {
        let fixture = TemporaryFixture::empty("sweetpad-folder-exception");
        let xcodeproj = fixture.0.join("App.xcodeproj");
        fs::create_dir_all(&xcodeproj).unwrap();
        fs::create_dir_all(fixture.0.join("App/Core")).unwrap();
        fs::write(fixture.0.join("App/Main.swift"), "").unwrap();
        fs::write(fixture.0.join("App/Core/Model.swift"), "").unwrap();
        let pbxproj = r#"// !$*UTF8*$!
{
    archiveVersion = 1;
    objectVersion = 77;
    objects = {
        PROJ = { isa = PBXProject; buildConfigurationList = LIST; mainGroup = MAIN; targets = (APP); };
        MAIN = { isa = PBXGroup; sourceTree = "<group>"; children = (SYNC); };
        SYNC = { isa = PBXFileSystemSynchronizedRootGroup; path = App; sourceTree = "<group>"; exceptions = (EXC); explicitFolders = (EXPLICIT); };
        EXC = { isa = PBXFileSystemSynchronizedBuildFileExceptionSet; target = APP; membershipExceptions = (Core); };
        APP = { isa = PBXNativeTarget; name = App; productType = "com.apple.product-type.framework"; buildConfigurationList = LIST; buildPhases = (SOURCES); fileSystemSynchronizedGroups = (SYNC); };
        SOURCES = { isa = PBXSourcesBuildPhase; files = (); };
        LIST = { isa = XCConfigurationList; buildConfigurations = (DEBUG); defaultConfigurationName = Debug; };
        DEBUG = { isa = XCBuildConfiguration; name = Debug; buildSettings = {}; };
    };
    rootObject = PROJ;
}
"#;
        fs::write(
            xcodeproj.join("project.pbxproj"),
            pbxproj.replace("EXPLICIT", explicit),
        )
        .unwrap();
        pif(&xcodeproj)
            .unwrap()
            .iter()
            .filter_map(|object| object["contents"]["buildPhases"].as_array())
            .flatten()
            .filter_map(|phase| phase["buildFiles"].as_array())
            .map(Vec::len)
            .sum::<usize>()
    };
    assert_eq!(sources(""), 2);
    assert_eq!(sources("Core"), 1);
}

/// A synchronized folder's intent definitions take their `ATTRIBUTES` from
/// the target's exception set. Xcode 27 dumped the probe with these files
/// and attributes added: `public` for none, `codegen` and (in the target
/// without a set) all of them, `no_codegen` for `no_codegen`, nothing for
/// `Project`, and only `headerVisibility` for `Public` and `Private`.
#[test]
fn a_synchronized_folders_intent_definitions_take_the_sets_attributes() {
    fn walk<'a>(value: &'a Value, f: &mut dyn FnMut(&'a Value)) {
        f(value);
        match value {
            Value::Object(map) => map.values().for_each(|v| walk(v, f)),
            Value::Array(items) => items.iter().for_each(|v| walk(v, f)),
            _ => {}
        }
    }
    let fixture = TemporaryFixture::probe();
    let dir = &fixture.0;
    let plist = fs::read(lib_dir().join("ci/fixture-intents/Src/None.intentdefinition")).unwrap();
    let attributes = [
        ("SyncNone", None),
        ("SyncNo", Some("no_codegen")),
        ("SyncPublic", Some("Public")),
        ("SyncCodegen", Some("codegen")),
        ("SyncProject", Some("Project")),
        ("SyncPrivate", Some("Private,\n\t\t\t\t\tcodegen")),
    ];
    let mut entries = String::new();
    for (name, attribute) in attributes {
        fs::write(
            dir.join(format!("Probe/Synced/{name}.intentdefinition")),
            &plist,
        )
        .unwrap();
        if let Some(attribute) = attribute {
            writeln!(
                entries,
                "\t\t\t\t{name}.intentdefinition = (\n\t\t\t\t\t{attribute},\n\t\t\t\t);"
            )
            .unwrap();
        }
    }
    let pbxproj = dir.join("Probe/Probe.xcodeproj/project.pbxproj");
    let text = fs::read_to_string(&pbxproj).unwrap();
    let anchor = "\t\t\t\tSub/c.swift = (\n";
    assert!(text.contains(anchor));
    fs::write(
        &pbxproj,
        text.replacen(anchor, &format!("{entries}{anchor}"), 1),
    )
    .unwrap();

    let emitted = pif(&dir.join("Probe/Probe.xcodeproj")).unwrap();
    let mut paths = HashMap::new();
    let mut found: Vec<(String, String)> = Vec::new();
    for object in &emitted {
        walk(object, &mut |v| {
            if v["type"] == "file"
                && let (Some(guid), Some(path)) = (v["guid"].as_str(), v["path"].as_str())
            {
                paths.insert(guid.to_string(), path.to_string());
            }
        });
    }
    for object in &emitted {
        walk(object, &mut |v| {
            let Some(path) = v["fileReference"].as_str().and_then(|g| paths.get(g)) else {
                return;
            };
            if let Some(name) = path.strip_suffix(".intentdefinition") {
                let keys = ["intentsCodegenVisibility", "headerVisibility"]
                    .iter()
                    .filter_map(|k| v[*k].as_str().map(|value| format!("{k}={value}")))
                    .collect::<Vec<_>>()
                    .join(" ");
                found.push((name.to_string(), keys));
            }
        });
    }
    found.sort();
    let pairs = |list: &[(&str, &str)]| {
        list.iter()
            .map(|(a, b)| ((*a).to_string(), (*b).to_string()))
            .collect::<Vec<_>>()
    };
    let public = "intentsCodegenVisibility=public";
    let mut expected = pairs(&[
        ("SyncCodegen", public),
        ("SyncNo", "intentsCodegenVisibility=no_codegen"),
        ("SyncNone", public),
        ("SyncPrivate", "headerVisibility=private"),
        ("SyncProject", ""),
        ("SyncPublic", "headerVisibility=public"),
    ]);
    expected.extend(pairs(&[
        ("SyncCodegen", public),
        ("SyncNo", public),
        ("SyncNone", public),
        ("SyncPrivate", public),
        ("SyncProject", public),
        ("SyncPublic", public),
    ]));
    expected.sort();
    assert_eq!(found, expected);
}

/// A target that runs a package's build-tool plugin depends on the plugin
/// product, as Xcode 27's PIF for the fixture has it.
#[test]
fn a_build_tool_plugin_is_a_dependency_of_the_target_that_runs_it() {
    let dir = lib_dir().join("ci/fixture-build-tool-plugin");
    let emitted = pif(&dir.join("PluginApp.xcodeproj")).unwrap();
    let app = emitted
        .iter()
        .find(|o| o["type"] == "target" && o["contents"]["name"] == "PluginApp")
        .unwrap();
    assert_eq!(
        app["contents"]["dependencies"],
        serde_json::json!([{"guid": "PACKAGE-PRODUCT:gen_GenPlugin.GenPlugin", "name": "GenPlugin"}])
    );
}

/// A project from before `packageProductDependencies` links a product in its
/// Frameworks phase alone, which Xcode builds before the target all the same.
#[test]
fn a_product_only_the_frameworks_phase_links_is_a_dependency() {
    let project = |listed: &str| {
        format!(
            r#"// !$*UTF8*$!
{{ archiveVersion = 1; classes = {{}}; objectVersion = 60; rootObject = P; objects = {{
P = {{isa = PBXProject; mainGroup = G; projectDirPath = ""; projectRoot = ""; targets = (T); packageReferences = (R); buildConfigurationList = CL; }};
G = {{isa = PBXGroup; children = (A); sourceTree = "<group>"; }};
A = {{isa = PBXFileReference; explicitFileType = wrapper.application; path = App.app; sourceTree = BUILT_PRODUCTS_DIR; }};
R = {{isa = XCRemoteSwiftPackageReference; repositoryURL = "https://example.com/a/kit"; requirement = {{kind = upToNextMajorVersion; minimumVersion = 1.0.0; }}; }};
D = {{isa = XCSwiftPackageProductDependency; package = R; productName = Kit; }};
B = {{isa = PBXBuildFile; productRef = D; }};
F = {{isa = PBXFrameworksBuildPhase; files = (B); }};
T = {{isa = PBXNativeTarget; name = App; buildConfigurationList = CL; buildPhases = (F); dependencies = (); packageProductDependencies = ({listed}); productReference = A; productType = "com.apple.product-type.application"; }};
CL = {{isa = XCConfigurationList; buildConfigurations = (C); defaultConfigurationName = Debug; }};
C = {{isa = XCBuildConfiguration; name = Debug; buildSettings = {{}}; }};
}}; }}"#
        )
    };
    let dir = std::env::temp_dir().join(format!("sweetpad-linked-product-{}", std::process::id()));
    let path = dir.join("App.xcodeproj");
    std::fs::create_dir_all(&path).unwrap();
    for listed in ["D", ""] {
        std::fs::write(path.join("project.pbxproj"), project(listed)).unwrap();
        let emitted = pif(&path).unwrap();
        let app = emitted.iter().find(|o| o["type"] == "target").unwrap();
        assert_eq!(
            app["contents"]["dependencies"],
            serde_json::json!([{"guid": "PACKAGE-PRODUCT:kit_Kit.Kit", "name": "Kit"}]),
            "listed: {listed:?}"
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Two projects of a workspace each have a framework named `Core`; a
/// scheme's `BlueprintIdentifier` and container pick out which one it means.
#[test]
fn a_targets_project_and_id_tell_it_from_another_of_its_name() {
    use sweetpad_lib::workspace_pif::project_target_guid;
    let dir = lib_dir().join("ci/fixture-name-collision");
    let emitted = pif(&dir.join("W.xcworkspace")).unwrap();
    let target = |guid: &str| {
        emitted
            .iter()
            .find(|o| o["type"] == "target" && o["contents"]["guid"] == guid)
            .map(|o| o["contents"]["name"].clone())
    };
    let a = project_target_guid(
        &emitted,
        &dir.join("A/A.xcodeproj"),
        "713A507CC4F0928C3AFD6809",
    )
    .unwrap();
    let b = project_target_guid(
        &emitted,
        &dir.join("B/B.xcodeproj"),
        "13D97D987A7E5AF1ED577B2E",
    )
    .unwrap();
    assert_ne!(a, b);
    assert_eq!(target(&a), Some("Core".into()));
    assert_eq!(target(&b), Some("Core".into()));
    assert_eq!(
        project_target_guid(
            &emitted,
            &dir.join("A/A.xcodeproj"),
            "13D97D987A7E5AF1ED577B2E"
        ),
        None
    );
}

/// SwiftPM emits a plugin product as an aggregate target. A project target
/// that depends on one, directly or through a target it depends on, runs the
/// plugin; a package target's plugins are SwiftPM's to run.
#[test]
fn project_targets_that_run_a_plugin_are_found_through_their_dependencies() {
    use serde_json::json;
    let target = |guid: &str, name: &str, kind: &str, deps: &[&str]| {
        json!({ "type": "target", "contents": {
            "guid": guid, "name": name, "type": kind,
            "dependencies": deps.iter().map(|g| json!({ "guid": g })).collect::<Vec<_>>(),
        } })
    };
    let plugin = "PACKAGE-PRODUCT:gen_GenPlugin.GenPlugin";
    let library = "PACKAGE-PRODUCT:gen_Greeting.Greeting";
    let emitted = [
        json!({ "type": "workspace", "contents": {} }),
        target("A", "App", "standard", &["K", library]),
        target("K", "Kit", "standard", &[plugin]),
        target("O", "Other", "standard", &[plugin]),
        target(
            plugin,
            "GenPlugin-product",
            "aggregate",
            &["PACKAGE-TARGET:GenPlugin"],
        ),
        target(
            library,
            "Greeting",
            "packageProduct",
            &["PACKAGE-TARGET:Greeting"],
        ),
        target("PACKAGE-TARGET:Greeting", "Greeting", "standard", &[plugin]),
    ];
    let found = sweetpad_lib::workspace_pif::project_target_plugins(&emitted, &["App".into()]);
    assert_eq!(found, [("Kit".to_string(), "GenPlugin".to_string())]);
}

/// A synthetic project built to touch every mapping rule: copy destinations,
/// script and rule options, legacy and aggregate targets, platform filters,
/// text encodings, synchronized folders and their exceptions, a project
/// reference and a workspace in a sibling folder.
#[test]
fn probe_fixture_matches_xcodebuild_dump() {
    let fixture = TemporaryFixture::probe();
    let dir = &fixture.0;
    // Xcode's random GUID for a variant group with neither a Base nor an
    // English translation, in the tree and in two targets' build files, and
    // an unnamed build rule's name.
    let cases: Vec<_> = [
        ("Probe/Probe.xcodeproj", "Probe.dumpPIF.json", 7),
        ("WS/Probe.xcworkspace", "ProbeWorkspace.dumpPIF.json", 7),
    ]
    .into_iter()
    .map(|(container, dump, baseline)| {
        let found = differences(&dir.join(container), &dir.join(dump), "$(FIXTURE_DIR)", dir);
        (container.to_string(), found, baseline)
    })
    .collect();
    assert_within(&cases);
}

#[test]
fn corpus_matches_xcodebuild_dumps() {
    // NetNewsWire's "Recovered References" group has a random GUID.
    const BASELINES: &[(&str, usize)] = &[("netnewswire", 2)];
    let corpus = lib_dir().join("corpus");
    let pristine = TemporaryFixture::new(&corpus);
    let dumps = lib_dir().join("fixtures/_pif/xcode-27.0.0");
    let index: HashMap<String, String> =
        serde_json::from_str(&fs::read_to_string(dumps.join("index.json")).unwrap()).unwrap();
    let mut cases = Vec::new();
    for (name, container) in &index {
        let root = if (name.starts_with("kingfisher-")
            || name.starts_with("alamofire-")
            || name.starts_with("tuist-"))
            && pristine.0.join(container).exists()
        {
            &pristine.0
        } else {
            &corpus
        };
        let container = root.join(container);
        if !container.exists() {
            continue;
        }
        let baseline = BASELINES
            .iter()
            .find(|(n, _)| n == name)
            .map_or(0, |(_, b)| *b);
        let found = differences(
            &container,
            &dumps.join(format!("{name}.json")),
            "$(CORPUS)",
            root,
        );
        cases.push((name.clone(), found, baseline));
    }
    if cases.is_empty() {
        eprintln!("no corpus checkout; the corpus PIF cases were skipped");
    }
    assert_within(&cases);
}

/// The root manifest's dependencies for a project: the package folders it
/// shows and the packages it declares, as Xcode lists them when it resolves.
#[test]
fn corpus_package_dependencies_match_xcode() {
    let corpus = lib_dir().join("corpus");
    let tuist = "tuist-fixtures/examples/xcode/xcode_project_with_packages_and_tests";
    let ice_cubes: Vec<String> = [
        "AppAccount",
        "Account",
        "Conversations",
        "DesignSystem",
        "Explore",
        "Env",
        "Models",
        "StatusKit",
        "MediaUI",
        "NetworkClient",
        "Lists",
        "Notifications",
        "Timeline",
    ]
    .iter()
    .map(|p| format!(".package(path: \"$(CORPUS)/ice-cubes/Packages/{p}\")"))
    .chain(
        [
            ".package(url: \"https://github.com/evgenyneu/keychain-swift\", branch: \"master\")",
            ".package(url: \"https://github.com/SFSafeSymbols/SFSafeSymbols\", from: \"4.1.1\")",
            ".package(url: \"https://github.com/wishkit/wishkit-ios.git\", from: \"4.1.1\")",
            ".package(url: \"https://github.com/RevenueCat/purchases-ios-spm\", from: \"5.28.0\")",
        ]
        .map(String::from),
    )
    .collect();
    let cases = [
        (
            format!("{tuist}/App.xcodeproj"),
            ["LibraryA", "LibraryB"]
                .map(|p| format!(".package(path: \"$(CORPUS)/{tuist}/App/{p}\")"))
                .to_vec(),
        ),
        ("ice-cubes/IceCubesApp.xcodeproj".to_string(), ice_cubes),
    ];
    let root = standardize(&corpus).to_string_lossy().into_owned();
    for (container, expected) in cases {
        let path = corpus.join(&container);
        if !path.exists() {
            eprintln!("no {container}; skipped");
            continue;
        }
        let packages = sweetpad_lib::workspace_pif::packages(&path).unwrap();
        let manifest = sweetpad_lib::workspace_pif::manifest(&packages).replace(&root, "$(CORPUS)");
        let dependencies: Vec<&str> = manifest
            .lines()
            .filter_map(|l| l.trim().strip_suffix(','))
            .filter(|l| l.starts_with(".package("))
            .collect();
        assert_eq!(dependencies, expected, "{container}");
    }
}
