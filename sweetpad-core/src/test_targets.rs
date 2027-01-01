//! The test targets of a project, a workspace or a package, with the Swift
//! files each one compiles. Read from the project files and the package
//! manifests alone, so a test can be listed before anything is built and
//! whatever scheme or test plan would run it.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use sweetpad_lib::{project, workspace};

use crate::package_members::{self, DumpError, ManifestTestTarget, Toolchain};

/// A test target and what it compiles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestTarget {
    /// The name `-only-testing:` takes.
    pub name: String,
    /// The `.xcodeproj` or the package directory that declares it.
    pub container: PathBuf,
    /// Its `.swift` files.
    pub swift_files: Vec<PathBuf>,
}

/// Why a container's test targets could not be read.
#[derive(Debug)]
pub enum Error {
    Project(project::Error),
    Workspace(workspace::Error),
    Package(DumpError),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Project(e) => e.fmt(f),
            Error::Workspace(e) => e.fmt(f),
            Error::Package(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

/// The test targets of `container`, a `.xcodeproj`, a `.xcworkspace` or a
/// `Package.swift`: its projects' first, then those of every local package it
/// reaches ([`package_members`]).
///
/// A member project or package that can't be read contributes nothing, as in
/// a scheme listing.
///
/// # Errors
///
/// When `container` itself can't be read.
pub fn test_targets(container: &Path, toolchain: &Toolchain) -> Result<Vec<TestTarget>, Error> {
    let container = project::absolutize(container);
    let directory = container.parent().unwrap_or(Path::new("/"));

    if container.file_name() == Some(OsStr::new("Package.swift")) {
        let package = package_members::standalone(directory, toolchain, Stdio::null())
            .map_err(Error::Package)?;
        return Ok(package_test_targets(directory, &package.test_targets));
    }

    let (projects, members) = if container.extension() == Some(OsStr::new("xcworkspace")) {
        let ws = workspace::open(&container).map_err(Error::Workspace)?;
        let members = package_members::resolve_workspace(&ws, toolchain);
        let projects = ws
            .project_refs
            .iter()
            .filter_map(|path| project::open(path).ok())
            .collect();
        (projects, members)
    } else {
        let project = project::open(&container).map_err(Error::Project)?;
        let members = package_members::resolve_project(&project, toolchain);
        (vec![project], members)
    };

    let mut targets: Vec<TestTarget> = projects.iter().flat_map(project_test_targets).collect();
    for member in members {
        let directory = spelled_from(directory, &member.path);
        targets.extend(package_test_targets(&directory, &member.test_targets));
    }
    Ok(targets)
}

fn project_test_targets(project: &project::Project) -> Vec<TestTarget> {
    let directory = project.path.parent().unwrap_or(Path::new("/"));
    project
        .targets
        .iter()
        .filter(|target| project::is_test_bundle_product_type(target.product_type.as_deref()))
        .map(|target| {
            let mut swift_files =
                project::target_source_files(&project.path, &target.name).unwrap_or_default();
            swift_files.retain(|path| is_swift_file(path));
            TestTarget {
                name: target.name.clone(),
                container: project.path.clone(),
                swift_files: swift_files
                    .iter()
                    .map(|path| spelled_from(directory, path))
                    .collect(),
            }
        })
        .collect()
}

fn package_test_targets(package: &Path, targets: &[ManifestTestTarget]) -> Vec<TestTarget> {
    targets
        .iter()
        .filter_map(|target| {
            let directory = target_directory(package, target, targets.len())?;
            let within = |path: &String| project::absolutize(&directory.join(path));
            let excluded: HashSet<PathBuf> = target.exclude.iter().map(within).collect();
            let mut swift_files = Vec::new();
            collect_swift_files(&directory, &excluded, &mut HashSet::new(), &mut swift_files);
            if let Some(sources) = &target.sources {
                let sources: Vec<PathBuf> = sources.iter().map(within).collect();
                swift_files.retain(|file| sources.iter().any(|source| file.starts_with(source)));
            }
            swift_files.sort();
            Some(TestTarget {
                name: target.name.clone(),
                container: package.to_path_buf(),
                swift_files,
            })
        })
        .collect()
}

/// Where SwiftPM looks for a test target's directory when the manifest doesn't
/// say, in order. Only the first that exists counts.
const TEST_DIRECTORIES: &[&str] = &["Tests", "Sources", "Source", "src", "srcs"];

/// A package test target's directory: the one its manifest names, or the one
/// named after it in the package's test directory, which a package's only test
/// target may take whole.
fn target_directory(package: &Path, target: &ManifestTestTarget, count: usize) -> Option<PathBuf> {
    if let Some(path) = &target.path {
        return Some(project::absolutize(&package.join(path)));
    }
    let tests = TEST_DIRECTORIES
        .iter()
        .map(|name| package.join(name))
        .find(|dir| dir.is_dir())?;
    let directory = tests.join(&target.name);
    if directory.is_dir() {
        return Some(directory);
    }
    (count == 1).then_some(tests)
}

/// Append the `.swift` files under `directory` the way SwiftPM walks a target:
/// through symlinks, past hidden files and Xcode's bundles.
fn collect_swift_files(
    directory: &Path,
    excluded: &HashSet<PathBuf>,
    visited: &mut HashSet<PathBuf>,
    out: &mut Vec<PathBuf>,
) {
    // A symlink can lead back up the tree.
    if !fs::canonicalize(directory).is_ok_and(|real| visited.insert(real)) {
        return;
    }
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_name().as_encoded_bytes().starts_with(b".") || excluded.contains(&path) {
            continue;
        }
        let bundle = path
            .extension()
            .and_then(OsStr::to_str)
            .is_some_and(|ext| matches!(ext, "xcodeproj" | "xcworkspace" | "playground"));
        if path.is_dir() {
            if !bundle {
                collect_swift_files(&path, excluded, visited, out);
            }
        } else if is_swift_file(&path) && entry.file_name() != "Package.swift" {
            out.push(path);
        }
    }
}

fn is_swift_file(path: &Path) -> bool {
    path.extension() == Some(OsStr::new("swift"))
}

/// `path`, which has its symlinks resolved, spelled the way `directory` is: in
/// a folder opened through a symlink, the editor names its files through it.
fn spelled_from(directory: &Path, path: &Path) -> PathBuf {
    directory
        .ancestors()
        .find_map(|ancestor| {
            let rest = path.strip_prefix(fs::canonicalize(ancestor).ok()?).ok()?;
            Some(ancestor.join(rest))
        })
        .unwrap_or_else(|| path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::ScratchDir;

    fn write(root: &Path, files: &[&str]) {
        for file in files {
            let path = root.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }
    }

    fn declared(name: &str) -> ManifestTestTarget {
        ManifestTestTarget {
            name: name.to_string(),
            path: None,
            exclude: Vec::new(),
            sources: None,
        }
    }

    /// Each target's name with its files, relative to the package.
    fn listed(package: &Path, targets: &[ManifestTestTarget]) -> Vec<(String, Vec<String>)> {
        package_test_targets(package, targets)
            .into_iter()
            .map(|target| {
                let files = target
                    .swift_files
                    .iter()
                    .map(|file| file.strip_prefix(package).unwrap().display().to_string())
                    .collect();
                (target.name, files)
            })
            .collect()
    }

    #[test]
    fn a_package_target_takes_the_directory_named_after_it() {
        let dir = ScratchDir::new("sweetpad-test-targets").unwrap();
        write(
            &dir,
            &[
                "Package.swift",
                "Sources/Lib/Lib.swift",
                "Tests/LibTests/LibTests.swift",
                "Tests/LibTests/Nested/MoreTests.swift",
                "Tests/LibTests/notes.md",
                "Tests/LibTests/.hidden/Old.swift",
                "Tests/OtherTests/OtherTests.swift",
            ],
        );
        assert_eq!(
            listed(
                &dir,
                &[
                    declared("LibTests"),
                    declared("OtherTests"),
                    declared("Gone")
                ]
            ),
            [
                (
                    "LibTests".to_string(),
                    vec![
                        "Tests/LibTests/LibTests.swift".to_string(),
                        "Tests/LibTests/Nested/MoreTests.swift".to_string(),
                    ]
                ),
                (
                    "OtherTests".to_string(),
                    vec!["Tests/OtherTests/OtherTests.swift".to_string()]
                ),
            ]
        );
    }

    #[test]
    fn a_packages_only_test_target_may_take_the_whole_test_directory() {
        let dir = ScratchDir::new("sweetpad-test-targets").unwrap();
        write(&dir, &["Tests/LibTests.swift"]);
        assert_eq!(
            listed(&dir, &[declared("LibTests")]),
            [(
                "LibTests".to_string(),
                vec!["Tests/LibTests.swift".to_string()]
            )]
        );
    }

    #[test]
    fn a_package_target_honors_its_path_sources_and_exclusions() {
        let dir = ScratchDir::new("sweetpad-test-targets").unwrap();
        write(
            &dir,
            &[
                "Checks/Unit/ATests.swift",
                "Checks/Unit/Fixtures/Sample.swift",
                "Checks/Single.swift",
                "Checks/Ignored.swift",
            ],
        );
        let target = ManifestTestTarget {
            path: Some("./Checks/".to_string()),
            exclude: vec!["Unit/Fixtures".to_string()],
            sources: Some(vec!["Unit".to_string(), "Single.swift".to_string()]),
            ..declared("LibTests")
        };
        assert_eq!(
            listed(&dir, &[target]),
            [(
                "LibTests".to_string(),
                vec![
                    "Checks/Single.swift".to_string(),
                    "Checks/Unit/ATests.swift".to_string(),
                ]
            )]
        );
    }

    #[test]
    fn a_project_lists_its_test_bundles_with_what_they_compile() {
        let project = Path::new(env!("SWEETPAD_LIB_DIR")).join("fixtures/_synthetic-tests/project");
        let xcodeproj = project.join("TestProbe.xcodeproj");
        let expected = [TestTarget {
            name: "LibTests".to_string(),
            container: project::absolutize(&xcodeproj),
            swift_files: vec![project::absolutize(&project.join("Tests/ProbeTests.swift"))],
        }];
        let toolchain = Toolchain::default();
        assert_eq!(test_targets(&xcodeproj, &toolchain).unwrap(), expected);
        // The workspace inside the project is the same container.
        let workspace = xcodeproj.join("project.xcworkspace");
        assert_eq!(test_targets(&workspace, &toolchain).unwrap(), expected);
    }

    #[cfg(unix)]
    #[test]
    fn a_path_is_spelled_through_the_symlink_its_container_was_opened_by() {
        let dir = ScratchDir::new("sweetpad-test-targets").unwrap();
        write(
            &dir,
            &["real/App/App.xcodeproj/x", "real/Pkg/Package.swift"],
        );
        let link = dir.join("link");
        std::os::unix::fs::symlink(dir.join("real"), &link).unwrap();
        let package = fs::canonicalize(dir.join("real/Pkg")).unwrap();
        assert_eq!(spelled_from(&link.join("App"), &package), link.join("Pkg"));
        assert_eq!(
            spelled_from(&link.join("App"), Path::new("/elsewhere/Pkg")),
            Path::new("/elsewhere/Pkg")
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_projects_files_are_spelled_the_way_it_was_opened() {
        let dir = ScratchDir::new("sweetpad-test-targets").unwrap();
        let project = dir.join("link");
        let fixture = Path::new(env!("SWEETPAD_LIB_DIR")).join("fixtures/_synthetic-tests/project");
        std::os::unix::fs::symlink(fixture, &project).unwrap();
        let xcodeproj = project.join("TestProbe.xcodeproj");
        let expected = [TestTarget {
            name: "LibTests".to_string(),
            container: xcodeproj.clone(),
            swift_files: vec![project.join("Tests/ProbeTests.swift")],
        }];
        let toolchain = Toolchain::default();
        for container in [xcodeproj.clone(), xcodeproj.join("project.xcworkspace")] {
            let targets = test_targets(&container, &toolchain).unwrap();
            assert_eq!(targets, expected, "{}", container.display());
        }
    }
}
