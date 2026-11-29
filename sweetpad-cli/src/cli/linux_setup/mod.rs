//! What a Linux machine needs to build for Apple platforms, found or put in
//! place: the host packages, the pinned Swift and its Darwin archiver.
//! `setup` runs the steps that are not done yet; `doctor` and the build
//! look the same things up, so neither needs `linux-env.sh` on `PATH`.

pub(crate) mod host;
pub(crate) mod metal;
pub(crate) mod swift;

use std::fs;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// `name` on `PATH`, when it is an executable file.
pub(crate) fn on_path(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(name))
        .find(|candidate| executable(candidate))
}

fn executable(path: &Path) -> bool {
    std::fs::metadata(path)
        .is_ok_and(|info| info.is_file() && info.permissions().mode() & 0o111 != 0)
}

/// The Darwin archiver in the pinned Swift toolchain.
pub(crate) fn archiver() -> Option<PathBuf> {
    swift::pinned()
        .map(|s| s.bin.join("llvm-ar"))
        .filter(|p| executable(p))
}

/// Keep the lock file in place so a new arrival always locks the same inode.
fn install_lock(path: &Path, name: &str, note: &mut dyn FnMut(&str)) -> Result<fs::File, String> {
    let file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|e| format!("Couldn't open {}: {e}.", path.display()))?;
    match file.try_lock() {
        Ok(()) => {}
        Err(fs::TryLockError::WouldBlock) => {
            note(&format!(
                "Waiting for another {name} setup ({})",
                path.display()
            ));
            file.lock()
                .map_err(|e| format!("Couldn't lock {}: {e}.", path.display()))?;
        }
        Err(fs::TryLockError::Error(e)) => {
            return Err(format!("Couldn't lock {}: {e}.", path.display()));
        }
    }
    Ok(file)
}
