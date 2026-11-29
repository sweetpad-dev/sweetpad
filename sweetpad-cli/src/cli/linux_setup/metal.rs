//! Select the shader compiler for Linux builds and install the optional Apple tools under Wine.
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
pub(crate) const MISSING: &str = "This build needs the Metal shader tools. Run 'sweetpad setup metal' or set SWEETPAD_METAL_TOOLS to the bin directory of a sweetpad-metal release.";
#[cfg(all(target_os = "linux", not(target_arch = "x86_64")))]
pub(crate) const MISSING: &str = "This build needs the Metal shader tools. Set SWEETPAD_METAL_TOOLS to the bin directory of a sweetpad-metal release for this Linux host.";
const MANIFEST: &str = "installation.json";
const BIN: &str = "metal/32023/bin";

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Installation {
    package: String,
    bin: PathBuf,
    wine: PathBuf,
    prefix: PathBuf,
    pub(crate) version: String,
}

/// The shader tools pinned to a single Swift Build invocation.
#[derive(Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum Toolchain {
    Wine(Installation),
    Standalone { standalone_bin: PathBuf },
}

impl Toolchain {
    pub(crate) fn selected() -> Result<Option<Self>, CliError> {
        match std::env::var_os("SWEETPAD_METAL_TOOLS") {
            Some(dir) => Self::standalone(Path::new(&dir)).map(Some),
            None => Ok(installed().map(Self::Wine)),
        }
    }

    fn standalone(dir: &Path) -> Result<Self, CliError> {
        let invalid = |path: &Path| {
            CliError::new(format!(
                "SWEETPAD_METAL_TOOLS needs the bin directory of a sweetpad-metal release with executable metal and metallib tools. Couldn't use {}.",
                path.display()
            ))
            .kind(ErrorKind::ToolMissing)
        };
        let bin = dir.canonicalize().map_err(|_| invalid(dir))?;
        for name in TOOLS {
            let tool = bin.join(name);
            if !super::executable(&tool) {
                return Err(invalid(&tool));
            }
        }
        Ok(Self::Standalone {
            standalone_bin: bin,
        })
    }

    fn read(dir: &Path) -> Option<Self> {
        let bytes = cache::read_file(&dir.join(MANIFEST), 16 * 1024).ok()?;
        let tools: Self = serde_json::from_slice(&bytes).ok()?;
        match &tools {
            Self::Wine(wine) if !wine.available() => None,
            Self::Standalone { standalone_bin } if !standalone_bin.is_absolute() => None,
            _ => Some(tools),
        }
    }

    pub(crate) fn bin(&self) -> &Path {
        match self {
            Self::Wine(wine) => &wine.bin,
            Self::Standalone { standalone_bin } => standalone_bin,
        }
    }

    pub(crate) fn recorded_in(&self, dir: &Path) -> bool {
        Self::read(dir).is_some_and(|saved| {
            std::mem::discriminant(&saved) == std::mem::discriminant(self)
                && saved.bin() == self.bin()
        })
    }

    pub(crate) fn save(&self, dir: &Path) -> std::io::Result<()> {
        save_manifest(dir, self)
    }
}

fn save_manifest(dir: &Path, tools: &impl Serialize) -> std::io::Result<()> {
    cache::write_file(&dir.join(MANIFEST), &serde_json::to_vec(tools)?)
}

impl Installation {
    fn read(dir: &Path) -> Option<Self> {
        match Toolchain::read(dir)? {
            Toolchain::Wine(wine) => Some(wine),
            Toolchain::Standalone { .. } => None,
        }
    }

    fn available(&self) -> bool {
        self.package == apple_account::METAL_RELEASE
            && super::executable(&self.wine)
            && TOOLS
                .iter()
                .all(|tool| self.bin.join(format!("{tool}.exe")).is_file())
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
        ", or run 'sweetpad setup metal --install-system-packages'"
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
    save_manifest(&root, &tools).map_err(io_error)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standalone_builds_pin_both_executable_tools_in_their_own_manifest() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let root = crate::cli::testdir::TempDir::new("standalone-metal-selection");
        let release = root.join("release bin");
        fs::create_dir(&release).unwrap();
        let alias = root.join("current");
        symlink(&release, &alias).unwrap();
        for name in TOOLS {
            fs::write(release.join(name), b"tool").unwrap();
        }
        assert!(Toolchain::standalone(&alias).is_err());
        fs::set_permissions(release.join("metal"), fs::Permissions::from_mode(0o755)).unwrap();
        assert!(
            Toolchain::standalone(&alias)
                .unwrap_err()
                .to_string()
                .contains("metallib")
        );
        fs::set_permissions(release.join("metallib"), fs::Permissions::from_mode(0o755)).unwrap();
        let tools = Toolchain::standalone(&alias).unwrap();
        tools.save(&root).unwrap();
        assert!(tools.recorded_in(&root));
        assert_eq!(
            Toolchain::read(&root).unwrap().bin(),
            release.canonicalize().unwrap()
        );
        assert!(Installation::read(&root).is_none());
    }
}
