//! The check macOS makes when an app that was built anew starts for the first time.

use std::io;
use std::path::Path;

/// Have macOS check `executable` now rather than at its real start, without running any of its code.
///
/// The check (`syspolicyd`, then `XprotectService`) follows the first start of an app that was created, not
/// that of one which a build only updated. A debugger that attaches meanwhile, as one that waits for the app
/// does, loses it: the app runs on without stopping. That the two coincide is observed, the reason isn't known.
/// A start that is suspended and then killed is enough to trigger the check, while `codesign --verify` and
/// `spctl --assess` aren't.
///
/// Does nothing on other systems.
///
/// # Errors
/// When the executable can't be started.
#[cfg(target_os = "macos")]
pub fn check_ahead(executable: &Path) -> io::Result<()> {
    use std::ffi::CString;
    use std::mem::MaybeUninit;
    use std::os::unix::ffi::OsStrExt;
    use std::ptr;

    fn check(status: libc::c_int) -> io::Result<()> {
        match status {
            0 => Ok(()),
            code => Err(io::Error::from_raw_os_error(code)),
        }
    }

    let path = CString::new(executable.as_os_str().as_bytes())?;
    let arguments = [path.as_ptr().cast_mut(), ptr::null_mut()];
    let environment = [ptr::null_mut()];
    // The process must not hold the files that this one has open
    let flags = libc::POSIX_SPAWN_START_SUSPENDED | libc::POSIX_SPAWN_CLOEXEC_DEFAULT;
    let flags = libc::c_short::try_from(flags).map_err(io::Error::other)?;

    let mut attributes = MaybeUninit::uninit();
    let mut pid = 0;
    // SAFETY: the attributes are initialized before their use and destroyed once, and the strings and the
    // null-terminated arrays outlive the call.
    unsafe {
        check(libc::posix_spawnattr_init(attributes.as_mut_ptr()))?;
        let spawned = check(libc::posix_spawnattr_setflags(
            attributes.as_mut_ptr(),
            flags,
        ))
        .and_then(|()| {
            check(libc::posix_spawn(
                &raw mut pid,
                path.as_ptr(),
                ptr::null(),
                attributes.as_ptr(),
                arguments.as_ptr(),
                environment.as_ptr(),
            ))
        });
        libc::posix_spawnattr_destroy(attributes.as_mut_ptr());
        spawned?;
    }
    // SAFETY: the process is a child that nothing else waits for, so the number is still its own.
    unsafe {
        libc::kill(pid, libc::SIGKILL);
        while libc::waitpid(pid, ptr::null_mut(), 0) == -1
            && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted
        {}
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
#[allow(clippy::missing_errors_doc, clippy::unnecessary_wraps)]
pub fn check_ahead(_executable: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn starts_the_executable_without_running_it() {
        let dir = std::env::temp_dir().join(format!("sweetpad-first-start-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (script, ran) = (dir.join("script"), dir.join("ran"));
        std::fs::write(&script, format!("#!/bin/sh\ntouch '{}'\n", ran.display())).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

        check_ahead(&script).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(!ran.exists());
        assert!(check_ahead(&dir.join("missing")).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
