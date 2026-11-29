//! The optional Apple Windows Metal installation. Publish the paths only after
//! both Apple executables produce a library under the private Wine prefix.
mod launcher;

use std::fs;
use std::io::Read;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};
use sweetpad_lib::{cache, scratch::ScratchDir};

use super::host::{self, Host, Manager};
use crate::cli::{CliError, ErrorKind, apple_account};

pub(crate) use launcher::run_tool;
pub(crate) const TOOLS: [&str; 2] = ["metal", "metallib"];
#[cfg(any(not(target_os = "linux"), target_arch = "x86_64"))]
pub(crate) const MISSING: &str =
    "This build needs the Metal shader tools. Run 'sweetpad setup --metal', then retry your build.";
#[cfg(all(target_os = "linux", not(target_arch = "x86_64")))]
pub(crate) const MISSING: &str = "This build needs the Metal shader tools. Use x86-64 Linux with 'sweetpad setup --metal', or build on macOS.";
pub(crate) const MANIFEST: &str = "installation.json";
const BIN: &str = "metal/32023/bin";

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Installation {
    package: String,
    bin: PathBuf,
    wine: PathBuf,
    prefix: PathBuf,
    pub(crate) version: String,
}

impl Installation {
    fn read(dir: &Path) -> Option<Self> {
        let bytes = cache::read_file(&dir.join(MANIFEST), 16 * 1024).ok()?;
        let tools: Self = serde_json::from_slice(&bytes).ok()?;
        (tools.package == apple_account::METAL_RELEASE
            && super::executable(&tools.wine)
            && TOOLS
                .iter()
                .all(|tool| tools.bin.join(format!("{tool}.exe")).is_file()))
        .then_some(tools)
    }

    pub(crate) fn bin(&self) -> &Path {
        &self.bin
    }

    pub(crate) fn save(&self, dir: &Path) -> std::io::Result<()> {
        cache::write_file(&dir.join(MANIFEST), &serde_json::to_vec(self)?)
    }
}

pub(crate) fn installed() -> Option<Installation> {
    Installation::read(&cache::root().join("metal"))
}

fn find_wine() -> Option<PathBuf> {
    ["wine", "wine64"]
        .iter()
        .find_map(|name| super::on_path(name))
        .or_else(|| {
            let path = PathBuf::from("/usr/lib/wine/wine64");
            super::executable(&path).then_some(path)
        })
        .or_else(|| installed().map(|tools| tools.wine))
}

fn require_program(
    name: &str,
    find: impl Fn() -> Option<PathBuf>,
    package: &str,
    host: &Host,
    install_packages: bool,
    interactive: bool,
) -> Result<PathBuf, CliError> {
    if let Some(path) = find() {
        return std::path::absolute(path).map_err(io_error);
    }
    if install_packages && host.manager.is_some() {
        host::install(host, &[package.into()], interactive).map_err(CliError::new)?;
        if let Some(path) = find() {
            return std::path::absolute(path).map_err(io_error);
        }
    }
    let alternative = if host.manager.is_some() {
        ", or run 'sweetpad setup --metal --install-system-packages'"
    } else {
        ""
    };
    Err(CliError::new(format!(
        "Install {name} with your system package manager{alternative}."
    ))
    .kind(ErrorKind::ToolMissing))
}

pub(crate) fn wine(host: &Host, packages: bool, interactive: bool) -> Result<PathBuf, CliError> {
    let wine = require_program("Wine", find_wine, "wine", host, packages, interactive)?;
    checked(Command::new(&wine).arg("--version"), "Wine").map_err(CliError::new)?;
    Ok(wine)
}

fn io_error(error: impl std::fmt::Display) -> CliError {
    CliError::new(format!("Metal setup: {error}"))
}

fn checked(command: &mut Command, what: &str) -> Result<Vec<u8>, String> {
    let result = command
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Couldn't start {what}: {e}"))?;
    if !result.status.success() {
        return Err(format!(
            "{what} failed ({}): {}{}",
            result.status,
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        ));
    }
    Ok(result.stdout)
}

pub(crate) fn install(
    wine: &Path,
    host: &Host,
    packages: bool,
    interactive: bool,
    session: Option<&Path>,
    note: &mut dyn FnMut(&str),
) -> Result<(Installation, bool), CliError> {
    let root = cache::prepare(&cache::root(), Path::new("metal")).map_err(io_error)?;
    let _lock =
        super::install_lock(&root.join("setup.lock"), "Metal", note).map_err(CliError::new)?;
    if let Some(ready) = Installation::read(&root)
        && ready.wine == wine
        && probe(&ready, &root).is_ok()
    {
        return Ok((ready, true));
    }
    let extractor = require_program(
        "7-Zip",
        || ["7zz", "7z"].iter().find_map(|name| super::on_path(name)),
        if host.manager == Some(Manager::Apt) {
            "p7zip-full"
        } else {
            "7zip"
        },
        host,
        packages,
        interactive,
    )?;
    let archive = apple_account::download_metal(session, note).map_err(CliError::new)?;
    let (stage, generation) = loop {
        let stage = ScratchDir::new_in(&root, "install").map_err(io_error)?;
        let generation = stage.with_extension("tools");
        if !generation.exists() {
            break (stage, generation);
        }
    };
    let payload = stage.join("package");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&payload)
        .map_err(io_error)?;
    note("Extracting the Windows Metal tools");
    checked(
        Command::new(extractor)
            .arg("x")
            .arg("-y")
            .arg("-bd")
            .arg(format!("-o{}", payload.display()))
            .arg(&archive),
        "7-Zip",
    )
    .map_err(CliError::new)?;
    let mut tools = Installation {
        package: apple_account::METAL_RELEASE.into(),
        wine: wine.into(),
        bin: payload.join(BIN),
        prefix: root.join("wineprefix"),
        version: String::new(),
    };
    note("Checking the Metal compiler and linker");
    tools.version = probe(&tools, &stage).map_err(CliError::new)?;
    fs::rename(&payload, &generation).map_err(io_error)?;
    tools.bin = generation.join(BIN);
    tools.save(&root).map_err(io_error)?;
    Ok((tools, false))
}

fn probe(tools: &Installation, parent: &Path) -> Result<String, String> {
    let probe = ScratchDir::new_in(parent, "Metal probe").map_err(|e| e.to_string())?;
    let version = checked(tools.command("metal").arg("--version"), "metal --version")?;
    let source = probe.join("test shader.metal");
    let air = probe.join("test shader.air");
    let library = probe.join("test.metallib");
    let target = ["-target", "air64-apple-macosx13.0", "-std=metal3.0"];
    fs::write(&source, "#include <metal_stdlib>\nkernel void probe(device uint *out [[buffer(0)]]) { out[0] = 1; }\n").map_err(|e| e.to_string())?;
    checked(
        tools
            .command("metal")
            .arg("-c")
            .args(target)
            .arg(launcher::windows(&source))
            .arg("-o")
            .arg(launcher::windows(&air)),
        "Metal compile probe",
    )?;
    checked(
        tools
            .link_command()
            .args(target)
            .arg(launcher::windows(&air))
            .arg("-o")
            .arg(launcher::windows(&library)),
        "Metal link probe",
    )?;
    let mut magic = [0; 4];
    fs::File::open(library)
        .and_then(|mut f| f.read_exact(&mut magic))
        .map_err(|e| e.to_string())?;
    if magic != *b"MTLB" {
        return Err("The Metal probe produced an invalid library.".into());
    }
    Ok(String::from_utf8_lossy(&version)
        .lines()
        .next()
        .unwrap_or("Apple Metal")
        .trim()
        .into())
}
