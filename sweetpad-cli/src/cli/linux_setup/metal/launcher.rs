//! Swift Build passes POSIX paths, including joined search options. Wine's
//! private prefix maps drive Z to the Unix root.
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, ExitStatus};

use super::{Installation, MISSING, Toolchain};

pub(super) fn windows(path: &Path) -> String {
    format!("Z:{}", path.display())
}

impl Installation {
    pub(super) fn command(&self, tool: &str) -> Command {
        let mut command = Command::new(&self.wine);
        command.env("WINEPREFIX", &self.prefix);
        if std::env::var_os("WINEDEBUG").is_none() {
            command.env("WINEDEBUG", "-all");
        }
        command.arg(self.bin.join(format!("{tool}.exe")));
        command
    }

    // Swift Build uses metal for both compilation and linking. Let the
    // driver derive the AIR linker flags from the target, then run metallib
    // in the mode that accepts those flags.
    pub(super) fn link_command(&self) -> Command {
        let mut command = self.command("metal");
        command
            .arg(format!(
                "--ld-path={}",
                windows(&self.bin.join("metallib.exe"))
            ))
            .arg("-Wl,-flavor,air-lld");
        command
    }
}

fn argument(value: &str) -> String {
    if value.starts_with('/') {
        return format!("Z:{value}");
    }
    for prefix in [
        "-I",
        "-F",
        "-L",
        "-o",
        "-MF",
        "-isysroot",
        "-isystem",
        "-iquote",
        "-iframework",
        "-idirafter",
        "-include",
        "-imacros",
        "--sysroot=",
        "--ld-path=",
        "-fmodules-cache-path=",
        "-fmodule-map-file=",
        "-resource-dir=",
        "--serialize-diagnostics=",
        "@",
    ] {
        if let Some(path) = value
            .strip_prefix(prefix)
            .filter(|path| path.starts_with('/'))
        {
            return format!("{prefix}Z:{path}");
        }
    }
    value.into()
}

fn depfile(args: &[String]) -> Option<&Path> {
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "-MF" {
            return args.next().map(Path::new);
        }
        if let Some(path) = arg.strip_prefix("-MF") {
            return Some(Path::new(path));
        }
    }
    None
}

/// The compiler's makefile must refer to the files Swift Build can stat.
/// Keep Make escapes for spaces, hash signs and continued lines.
fn unix_dependencies(text: &str) -> String {
    let normalized = text.replace("\r\n", "\n");
    let mut out = String::with_capacity(normalized.len());
    let mut rest = normalized.as_str();
    let mut in_path = false;
    while !rest.is_empty() {
        if let Some(tail) = ["Z:", "z:", "Z\\:", "z\\:"].iter().find_map(|drive| {
            rest.strip_prefix(drive)
                .filter(|s| s.starts_with(['/', '\\']))
        }) {
            out.push('/');
            rest = &tail[1..];
            in_path = true;
            continue;
        }
        let Some(c) = rest.chars().next() else { break };
        rest = &rest[c.len_utf8()..];
        if c == '\\' && in_path {
            if let Some(next) = rest
                .chars()
                .next()
                .filter(|c| c.is_whitespace() || *c == '#')
            {
                out.push('\\');
                out.push(next);
                rest = &rest[next.len_utf8()..];
                in_path = next != '\n';
            } else {
                out.push('/');
            }
        } else {
            out.push(c);
            if c.is_whitespace() {
                in_path = false;
            }
        }
    }
    out
}

fn execute(tool: &str, args: &[String]) -> Result<ExitCode, String> {
    // Build tasks can run with a filtered environment. Use the installation
    // recorded beside this launcher, even when setup later selects another.
    let launcher = std::env::args_os().next().map(PathBuf::from);
    let saved = launcher
        .as_deref()
        .and_then(Path::parent)
        .filter(|dir| !dir.as_os_str().is_empty())
        .and_then(Toolchain::read)
        .or_else(|| super::super::on_path(tool).and_then(|p| Toolchain::read(p.parent()?)));
    let tools = match saved {
        Some(tools) => tools,
        None => Toolchain::selected()
            .map_err(|error| error.to_string())?
            .ok_or(MISSING)?,
    };
    let status = match tools {
        Toolchain::Standalone { standalone_bin } => {
            let executable = standalone_bin.join(tool);
            Command::new(&executable)
                .arg("--native-only")
                .args(args)
                .status()
                .map_err(|e| format!("Couldn't start {}: {e}", executable.display()))?
        }
        Toolchain::Wine(tools) => execute_wine(&tools, tool, args)?,
    };
    Ok(ExitCode::from(
        status
            .code()
            .and_then(|n| u8::try_from(n).ok())
            .unwrap_or(1),
    ))
}

fn execute_wine(tools: &Installation, tool: &str, args: &[String]) -> Result<ExitStatus, String> {
    let mut command = if tool == "metal"
        && args.iter().any(|v| {
            Path::new(v)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("air"))
        })
        && !args
            .iter()
            .any(|v| v == "-c" || v.starts_with("--ld-path=") || v.starts_with("-fuse-ld="))
    {
        tools.link_command()
    } else {
        tools.command(tool)
    };
    let mut literal = false;
    for arg in args {
        command.arg(if literal { arg.clone() } else { argument(arg) });
        literal = matches!(arg.as_str(), "-MT" | "-MQ" | "-D" | "-U");
    }
    let status = command
        .status()
        .map_err(|e| format!("Couldn't start Wine for {tool}: {e}"))?;
    if status.success()
        && let Some(path) = depfile(args).filter(|p| *p != Path::new("-"))
    {
        let failed = |e| {
            format!(
                "Couldn't translate Metal dependencies in {}: {e}",
                path.display()
            )
        };
        let deps = std::fs::read_to_string(path).map_err(failed)?;
        std::fs::write(path, unix_dependencies(&deps)).map_err(failed)?;
    }
    Ok(status)
}

#[allow(clippy::print_stderr)] // Raw diagnostic for the process invoking the compiler.
pub(crate) fn run_tool(tool: &str, args: &[String]) -> ExitCode {
    execute(tool, args).unwrap_or_else(|error| {
        eprintln!("{error}");
        ExitCode::FAILURE
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_swift_build_paths_without_changing_target_or_language() {
        for (value, expected) in [
            ("/work dir/Shader.metal", "Z:/work dir/Shader.metal"),
            ("-I/include dir", "-IZ:/include dir"),
            ("-MF/build dir/shader.dat", "-MFZ:/build dir/shader.dat"),
            ("-std=metal4.1", "-std=metal4.1"),
            (
                "air64-apple-ios15.6-simulator",
                "air64-apple-ios15.6-simulator",
            ),
            ("-DNAME=/path", "-DNAME=/path"),
        ] {
            assert_eq!(argument(value), expected);
        }
        assert_eq!(
            depfile(&["-MF".into(), "hello world.dat".into()]),
            Some(Path::new("hello world.dat"))
        );
    }

    #[test]
    fn dependencies_keep_make_escaping_and_continuations() {
        let deps =
            "dependencies: Z:/with\\ space/shader.metal \\\r\n  Z:\\src\\a.h z\\:/inc/a\\#b.h\r\n";
        assert_eq!(
            unix_dependencies(deps),
            "dependencies: /with\\ space/shader.metal \\\n  /src/a.h /inc/a\\#b.h\n"
        );
    }
}
