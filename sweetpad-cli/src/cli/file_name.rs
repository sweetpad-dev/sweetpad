//! File names taken from a project's own files. The stand-ins for Xcode's
//! resource compilers name their outputs after identifiers, classes and
//! languages in the document they compile, which can hold anything.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// `name` inside `directory`, or an error when `name` isn't a plain file name
/// and would land somewhere else.
pub(crate) fn inside(directory: &Path, name: &str) -> Result<PathBuf, String> {
    if Path::new(name).file_name() != Some(OsStr::new(name)) || name.contains('\0') {
        return Err(format!("invalid output file name {name:?}"));
    }
    Ok(directory.join(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_file_names_are_accepted() {
        let directory = Path::new("/out");
        for name in [
            "Main.nib",
            "..nib",
            "...nib",
            "a b+c@2x~ipad.png",
            "é.swift",
        ] {
            assert_eq!(inside(directory, name), Ok(directory.join(name)));
        }
        for name in [
            "",
            ".",
            "..",
            "/",
            "/a",
            "../a",
            "a/../../b",
            "a/b",
            "a/",
            "a/.",
            "a\0",
        ] {
            assert!(inside(directory, name).is_err(), "{name:?}");
        }
    }
}
