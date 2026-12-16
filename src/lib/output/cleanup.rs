// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! Deleting stale files from an output directory: the part shared by
//! `--clean` and `prune`, and the directory scan of `prune`.
//!
//! What to delete is decided by comparing the [`Paths`] of manifests; here
//! only files under the given root are ever touched, and symbolic links are
//! never followed below it.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::codec::OutputFormat;
use crate::output::manifest::{self, Paths, Problem};

/// What [`remove`] did. Every path is joined to the root.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Removal {
    /// The files deleted, sorted by path, then the directories they left
    /// empty, deepest first.
    pub removed: Vec<PathBuf>,
    pub failures: Vec<RemoveFailure>,
}

/// A file or directory that could not be deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoveFailure {
    pub path: PathBuf,
    /// Why, as given by the system.
    pub reason: String,
}

/// Deletes `files`, relative to `root`, then the directories this leaves
/// empty, up to and excluding `root`.
///
/// A missing file and a directory are skipped. A file below a symbolic link
/// to a directory is not deleted, since it is somewhere else; a file that is
/// itself a link is deleted as a link.
pub fn remove(root: &Path, files: impl IntoIterator<Item = PathBuf>) -> Removal {
    let mut removal = Removal::default();
    let mut parents = BTreeSet::new();
    for file in files.into_iter().collect::<BTreeSet<_>>() {
        let path = root.join(&file);
        match remove_file(root, &file) {
            Ok(true) => {
                parents.extend(file.ancestors().skip(1).map(Path::to_owned));
                removal.removed.push(path);
            }
            Ok(false) => {}
            Err(reason) => removal.failures.push(RemoveFailure { path, reason }),
        }
    }
    // The last ancestor of a relative path is the empty path: the root.
    let mut parents: Vec<PathBuf> = parents
        .into_iter()
        .filter(|p| !p.as_os_str().is_empty())
        .collect();
    parents.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    for dir in parents {
        let path = root.join(dir);
        match remove_if_empty(&path) {
            Ok(true) => removal.removed.push(path),
            Ok(false) => {}
            Err(e) => removal.failures.push(RemoveFailure {
                path,
                reason: e.to_string(),
            }),
        }
    }
    removal
}

/// Deletes `root/file`; `false` if there is no file there.
fn remove_file(root: &Path, file: &Path) -> Result<bool, String> {
    let mut path = root.to_owned();
    for component in file.parent().into_iter().flat_map(Path::components) {
        let Component::Normal(name) = component else {
            return Err("the path leaves the directory".into());
        };
        path.push(name);
        match fs::symlink_metadata(&path) {
            Ok(m) if m.is_symlink() => {
                return Err(format!("{} is a symbolic link", path.display()));
            }
            Ok(_) => {}
            Err(e) if is_missing(&e) => return Ok(false),
            Err(e) => return Err(e.to_string()),
        }
    }
    let path = root.join(file);
    match fs::symlink_metadata(&path) {
        Ok(m) if m.is_dir() => Ok(false),
        Ok(_) => fs::remove_file(&path).map(|()| true),
        Err(e) if is_missing(&e) => Ok(false),
        Err(e) => Err(e),
    }
    .map_err(|e| e.to_string())
}

/// Deletes the directory `path` if it is empty; `false` if it is not.
fn remove_if_empty(path: &Path) -> io::Result<bool> {
    if fs::read_dir(path)?.next().is_some() {
        return Ok(false);
    }
    fs::remove_dir(path).map(|()| true)
}

/// Nothing exists at the path, or one of its parents is a file.
fn is_missing(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    )
}

/// Why [`stale_images`] cannot say what to delete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PruneError {
    /// The directory has no manifest.
    NoManifest,
    /// The directory, one below it, or the manifest cannot be read.
    Unreadable { path: PathBuf, reason: String },
    /// The manifest is not valid.
    InvalidManifest {
        message: String,
        /// JSON Pointer of the node at fault, when there is one.
        pointer: Option<String>,
    },
}

/// The images under `dir`, at any depth, that its manifest does not list:
/// sorted, relative to `dir`. Deletes nothing.
pub fn stale_images(dir: &Path) -> Result<Vec<PathBuf>, PruneError> {
    // First, to tell a missing directory from one without a manifest.
    read_dir(dir)?;
    let listed = match manifest::read(dir) {
        Ok(Some(paths)) => paths,
        Ok(None) => return Err(PruneError::NoManifest),
        Err(Problem::Unreadable(reason)) => {
            return Err(PruneError::Unreadable {
                path: dir.join(manifest::FILE_NAME),
                reason,
            });
        }
        Err(Problem::Invalid { message, pointer }) => {
            return Err(PruneError::InvalidManifest { message, pointer });
        }
    };
    let mut stale = Vec::new();
    scan(dir, Path::new(""), &listed, &mut stale)?;
    stale.sort();
    Ok(stale)
}

fn read_dir(path: &Path) -> Result<Vec<fs::DirEntry>, PruneError> {
    fs::read_dir(path)
        .and_then(Iterator::collect)
        .map_err(|e| PruneError::Unreadable {
            path: path.to_owned(),
            reason: format!("cannot read directory: {e}"),
        })
}

/// Adds to `stale` the images under `root/relative` that are not `listed`.
fn scan(
    root: &Path,
    relative: &Path,
    listed: &Paths,
    stale: &mut Vec<PathBuf>,
) -> Result<(), PruneError> {
    for entry in read_dir(&root.join(relative))? {
        let path = relative.join(entry.file_name());
        // The type of the entry itself: a link to a directory is not one.
        let kind = entry.file_type().map_err(|e| PruneError::Unreadable {
            path: entry.path(),
            reason: format!("cannot read file: {e}"),
        })?;
        if kind.is_dir() {
            scan(root, &path, listed, stale)?;
        } else if is_image(&path) && !listed.contains(&with_slashes(&path)) {
            stale.push(path);
        }
    }
    Ok(())
}

/// True if the name ends with the extension of an output format.
fn is_image(path: &Path) -> bool {
    path.extension().is_some_and(|ext| {
        OutputFormat::ALL
            .iter()
            .any(|format| ext.eq_ignore_ascii_case(format.extension()))
    })
}

/// A relative path as manifests write it.
fn with_slashes(path: &Path) -> String {
    let segments: Vec<_> = path.iter().map(|s| s.to_string_lossy()).collect();
    segments.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(files: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for file in files {
            let path = dir.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, file).unwrap();
        }
        dir
    }

    fn remove_all(dir: &Path, files: &[&str]) -> Removal {
        remove(dir, files.iter().map(PathBuf::from))
    }

    fn joined(dir: &Path, paths: &[&str]) -> Vec<PathBuf> {
        paths.iter().map(|p| dir.join(p)).collect()
    }

    #[test]
    fn files_sorted_then_directories_deepest_first() {
        let dir = tree(&[
            "b/x.png",
            "a/deep/y.png",
            "a/deep/x.png",
            "c/x.png",
            "c/keep",
        ]);
        let removal = remove_all(
            dir.path(),
            &["c/x.png", "b/x.png", "a/deep/y.png", "a/deep/x.png"],
        );
        assert_eq!(
            removal.removed,
            joined(
                dir.path(),
                &[
                    "a/deep/x.png",
                    "a/deep/y.png",
                    "b/x.png",
                    "c/x.png",
                    "a/deep",
                    "a",
                    "b"
                ]
            )
        );
        assert_eq!(removal.failures, []);
        assert!(dir.path().join("c/keep").is_file());
    }

    #[test]
    fn missing_files_and_directories_are_skipped() {
        let dir = tree(&["a/b/x.png", "file"]);
        let removal = remove_all(
            dir.path(),
            &["a/b", "a/none.png", "none/x.png", "file/x.png"],
        );
        assert_eq!(removal, Removal::default());
        assert!(dir.path().join("a/b/x.png").is_file());
    }

    #[test]
    fn the_root_is_never_removed() {
        let dir = tree(&["x.png", "a/y.png"]);
        let removal = remove_all(dir.path(), &["x.png", "a/y.png"]);
        assert_eq!(removal.removed.len(), 3);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn paths_leaving_the_root_are_refused() {
        let dir = tree(&["secret.png", "out/x.png"]);
        let removal = remove_all(&dir.path().join("out"), &["../secret.png"]);
        assert_eq!(removal.removed, [] as [PathBuf; 0]);
        assert_eq!(removal.failures.len(), 1);
        assert!(dir.path().join("secret.png").is_file());
    }

    #[cfg(unix)]
    #[test]
    fn links_are_never_followed() {
        use std::os::unix::fs::symlink;
        let dir = tree(&["elsewhere/x.png", "target.png", "out/keep"]);
        let out = dir.path().join("out");
        symlink(dir.path().join("elsewhere"), out.join("art")).unwrap();
        symlink(dir.path().join("target.png"), out.join("link.png")).unwrap();
        let removal = remove_all(&out, &["art/x.png", "link.png"]);
        assert_eq!(removal.removed, joined(&out, &["link.png"]));
        assert_eq!(removal.failures.len(), 1);
        assert_eq!(removal.failures[0].path, out.join("art/x.png"));
        assert!(removal.failures[0].reason.contains("symbolic link"));
        assert!(dir.path().join("elsewhere/x.png").is_file());
        assert!(dir.path().join("target.png").is_file());
    }

    #[cfg(unix)]
    #[test]
    fn a_failure_does_not_stop_the_others() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tree(&["a/x.png", "b/x.png"]);
        let locked = dir.path().join("a");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
        let privileged = fs::write(locked.join("probe"), "").is_ok();
        let removal = remove_all(dir.path(), &["a/x.png", "b/x.png"]);
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        if privileged {
            return; // root ignores the permissions
        }
        assert_eq!(removal.removed, joined(dir.path(), &["b/x.png", "b"]));
        assert_eq!(removal.failures.len(), 1);
        assert_eq!(removal.failures[0].path, locked.join("x.png"));
    }
}
