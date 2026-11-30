//! Present each selected Xcode target to SwiftPM as a local package target.
//! The manifest and scratch files live under DerivedData. Project files stay
//! in place and the host tools still build in the workspace's package graph.
use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Component, Path, PathBuf};
use sweetpad_lib::destination::Platform;
use sweetpad_lib::workspace_pif::Package;

use serde_json::Value;
use sweetpad_lib::workspace_pif::project_plugins::{self, PluginTarget};

use super::{CliError, Invocation, Output, SchemeTarget, scheme_pif_target, write_changed};

pub(super) fn prepare(
    invocation: &Invocation,
    pif: &mut [Value],
    selected: &[SchemeTarget],
    packages: &[Package],
    out: &Output,
) -> Result<(), CliError> {
    let roots = selected
        .iter()
        .filter_map(|target| Some(scheme_pif_target(pif, target)?["guid"].as_str()?.to_owned()))
        .collect::<Vec<_>>();
    let platform = invocation.parameters["activeRunDestination"]["platform"]
        .as_str()
        .and_then(Platform::from_sdk);
    for target in project_plugins::targets(pif, &roots, platform) {
        let root = invocation
            .locations
            .intermediates
            .join("SweetPad/ProjectPlugins")
            .join(&target.guid);
        let scratch = invocation.locations.folder.join("SourcePackages");
        let manifest = inputs(&target, packages, &root).map_err(|e| {
            CliError::new(format!(
                "preparing inputs for plugins on '{}': {e}",
                target.name
            ))
        })?;
        write_changed(&root.join("Package.swift"), manifest.as_bytes())?;
        if let Ok(pins) = fs::read(invocation.packages.join("Package.resolved")) {
            write_changed(&root.join("Package.resolved"), &pins)?;
        }
        let dumped = invocation.dump_pif_in(&root, &scratch, out).map_err(|e| {
            CliError::new(format!(
                "evaluating build-tool plugins on '{}': {e}",
                target.name
            ))
        })?;
        project_plugins::attach(
            pif,
            &target,
            &dumped,
            &root,
            &scratch.join("plugins/outputs"),
        )
        .map_err(CliError::new)?;
    }
    Ok(())
}

/// Link the project tree so plugins can read configuration at its usual path.
fn inputs(target: &PluginTarget, packages: &[Package], root: &Path) -> std::io::Result<String> {
    const EXTRA: &str = "SweetPadPluginInputs";
    fs::create_dir_all(root)?;
    let mut entries = BTreeSet::new();
    for entry in fs::read_dir(&target.directory)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        // SwiftPM owns these names in the generated package.
        if matches!(
            name.as_str(),
            "Package.swift" | "Package.resolved" | ".build" | ".swiftpm" | ".git" | EXTRA
        ) || name.starts_with("Package@swift-")
            || root.starts_with(entry.path())
        {
            continue;
        }
        link(&entry.path(), &root.join(&name))?;
        entries.insert(name);
    }
    // Reusing DerivedData for another checkout must not expose files that
    // were removed from the project. SwiftPM owns the .build link.
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let name = entry.file_name();
        if entry.file_type()?.is_symlink()
            && name != ".build"
            && !entries.contains(name.to_string_lossy().as_ref())
        {
            fs::remove_file(entry.path())?;
        }
    }
    let relative = |(index, file): (usize, &PathBuf)| -> std::io::Result<String> {
        if let Ok(path) = file.strip_prefix(&target.directory)
            && path.components().all(|c| matches!(c, Component::Normal(_)))
            && path
                .iter()
                .next()
                .is_some_and(|n| entries.contains(n.to_string_lossy().as_ref()))
        {
            return Ok(path.to_string_lossy().into_owned());
        }
        let folder = Path::new(EXTRA).join(index.to_string());
        fs::create_dir_all(root.join(&folder))?;
        let path = folder.join(file.file_name().ok_or(std::io::ErrorKind::InvalidInput)?);
        link(file, &root.join(&path))?;
        Ok(path.to_string_lossy().into_owned())
    };
    let paths = target
        .sources
        .iter()
        .chain(&target.resources)
        .enumerate()
        .map(relative)
        .collect::<Result<Vec<_>, _>>()?;
    let (sources, resources) = paths.split_at(target.sources.len());
    let mut sources = sources.to_vec();
    if sources.is_empty() {
        fs::create_dir_all(root.join(EXTRA))?;
        let placeholder = format!("{EXTRA}/Empty.swift");
        if !root.join(&placeholder).exists() {
            fs::write(root.join(&placeholder), "")?;
        }
        sources.push(placeholder);
    }
    // A previous build may have staged different external inputs or an empty source.
    if root.join(EXTRA).is_dir() {
        entries.insert(EXTRA.to_owned());
    }
    let exclude = excluded_paths(
        root,
        entries,
        sources.iter().chain(resources).map(Path::new),
    )?;
    // A SwiftPM target cannot mix Swift and Clang sources. Its plugin still
    // receives the non-Swift inputs through the target's file list.
    let mut resources = resources.to_vec();
    let swift = |s: &String| {
        Path::new(s)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("swift"))
    };
    if sources.iter().any(swift) {
        sources.retain(|s| {
            if swift(s) {
                true
            } else {
                resources.push(s.clone());
                false
            }
        });
    }
    Ok(target.manifest(packages, &sources, &resources, &exclude))
}

/// SwiftPM also reports unhandled files to build-tool plugins, even with explicit
/// sources. Exclude siblings along each member's path, leaving directory resources whole.
fn excluded_paths<'a>(
    root: &Path,
    entries: BTreeSet<String>,
    members: impl Iterator<Item = &'a Path>,
) -> std::io::Result<Vec<String>> {
    let members: BTreeSet<_> = members.collect();
    let parents: BTreeSet<_> = members.iter().flat_map(|p| p.ancestors().skip(1)).collect();
    let mut pending: Vec<_> = entries.into_iter().map(PathBuf::from).collect();
    let mut exclude = Vec::new();
    while let Some(path) = pending.pop() {
        if members.contains(path.as_path()) {
            continue;
        }
        if parents.contains(path.as_path()) {
            for entry in fs::read_dir(root.join(&path))? {
                pending.push(path.join(entry?.file_name()));
            }
        } else {
            exclude.push(path.to_string_lossy().into_owned());
        }
    }
    exclude.sort_unstable();
    Ok(exclude)
}

fn link(source: &Path, dest: &Path) -> std::io::Result<()> {
    if let Ok(old) = fs::read_link(dest) {
        if old == source {
            return Ok(());
        }
        fs::remove_file(dest)?;
    }
    symlink(source, dest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::testdir::TempDir;

    #[test]
    fn proxy_excludes_nonmembers_in_shared_directories() {
        let temp = TempDir::new("sweetpad-plugin-members");
        let project = temp.join("Project");
        let proxy = temp.join("Proxy");
        for file in [
            "Shared/App/Member.swift",
            "Shared/App/AppOnly.swift",
            "Shared/Tests/Test.swift",
            "Shared/Tests/.swiftlint.yml",
            "Shared/Other/Other.swift",
            "Shared/Assets.bundle/Contents.txt",
        ] {
            let path = project.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, file).unwrap();
        }
        let sources = ["Shared/App/Member.swift", "Shared/Tests/Test.swift"];
        let resources = ["Shared/Assets.bundle"];
        let mut target = PluginTarget {
            guid: "T".into(),
            name: "Tests".into(),
            sources: Vec::new(),
            resources: resources.map(|p| project.join(p)).to_vec(),
            directory: project,
            development_region: "en".into(),
            kind: "library",
            plugins: vec![],
        };
        // The proxy already contains the placeholder from a build with no sources.
        inputs(&target, &[], &proxy).unwrap();
        target.sources = sources.map(|p| target.directory.join(p)).to_vec();
        let excludes = [
            "Shared/App/AppOnly.swift",
            "Shared/Other",
            "Shared/Tests/.swiftlint.yml",
            "SweetPadPluginInputs",
        ];
        assert_eq!(
            inputs(&target, &[], &proxy).unwrap(),
            target.manifest(
                &[],
                &sources.map(str::to_owned),
                &resources.map(str::to_owned),
                &excludes.map(str::to_owned),
            )
        );
        assert_eq!(
            fs::read_to_string(proxy.join("Shared/Tests/.swiftlint.yml")).unwrap(),
            "Shared/Tests/.swiftlint.yml"
        );
    }
}
