// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! The agent skill of `skills/pixel-perfect/`, embedded in the binary so that
//! the skill an agent reads always matches the binary it runs.

use std::borrow::Cow;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::schema::WORKSHEET_SCHEMA;

/// Name of the skill, and of the directory `install` writes it to.
pub const NAME: &str = "pixel-perfect";

/// The files of `skills/pixel-perfect/`, by path relative to it. A test
/// checks that this list equals the directory content.
pub const SOURCES: &[(&str, &str)] = &[
    ("SKILL.md", include_str!("../skills/pixel-perfect/SKILL.md")),
    (
        "references/diagnostics.md",
        include_str!("../skills/pixel-perfect/references/diagnostics.md"),
    ),
    (
        "references/worksheet-format.md",
        include_str!("../skills/pixel-perfect/references/worksheet-format.md"),
    ),
];

/// Where `install` writes the worksheet schema, relative to the skill.
pub const SCHEMA_PATH: &str = "references/worksheet.schema.json";

/// `SKILL.md` as printed and installed: the source with
/// `metadata.pixel-perfect-version` set to the version of this build.
pub fn skill_md() -> String {
    with_version(SOURCES[0].1, env!("CARGO_PKG_VERSION"))
}

/// Inserts `metadata: { pixel-perfect-version: <version> }` at the end of the
/// YAML front matter of `text`, or adds a front matter if it has none.
pub fn with_version(text: &str, version: &str) -> String {
    let metadata = format!("metadata:\n  pixel-perfect-version: \"{version}\"\n");
    let body = text.strip_prefix("---\n");
    match body.and_then(|b| b.find("\n---\n").map(|end| (b, end))) {
        Some((body, end)) => {
            let (front, rest) = body.split_at(end + 1);
            format!("---\n{front}{metadata}{rest}")
        }
        None => format!("---\n{metadata}---\n{text}"),
    }
}

/// The files `install` writes, by path relative to the skill directory.
pub fn files() -> Vec<(&'static str, Cow<'static, str>)> {
    let mut files = vec![(SOURCES[0].0, Cow::Owned(skill_md()))];
    files.extend(SOURCES[1..].iter().map(|&(p, t)| (p, Cow::Borrowed(t))));
    files.push((SCHEMA_PATH, Cow::Borrowed(WORKSHEET_SCHEMA)));
    files
}

/// What `install` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    /// The skill directory, `<dir>/pixel-perfect`.
    pub dir: PathBuf,
    /// Files created or replaced.
    pub written: usize,
    /// Files that already had exactly the new content, left untouched.
    pub unchanged: usize,
}

/// A file or directory `install` could not write.
#[derive(Debug, thiserror::Error)]
#[error("{}: cannot write: {source}", path.display())]
pub struct InstallError {
    pub path: PathBuf,
    #[source]
    pub source: io::Error,
}

/// Writes the skill to `<dir>/pixel-perfect/`, creating missing
/// directories. A file that already has exactly the new content is left
/// untouched; the others are replaced atomically. Other files in the
/// directory are never touched.
pub fn install(dir: &Path) -> Result<Installed, InstallError> {
    let root = dir.join(NAME);
    let mut installed = Installed {
        dir: root.clone(),
        written: 0,
        unchanged: 0,
    };
    for (relative, content) in files() {
        let path = root.join(relative);
        if fs::read(&path).is_ok_and(|old| old == content.as_bytes()) {
            installed.unchanged += 1;
            continue;
        }
        let parent = path.parent().unwrap_or(&root);
        fs::create_dir_all(parent).map_err(|source| InstallError {
            path: parent.to_owned(),
            source,
        })?;
        write_atomically(&path, content.as_bytes()).map_err(|source| InstallError {
            path: path.clone(),
            source,
        })?;
        installed.written += 1;
    }
    Ok(installed)
}

/// Replaces `path` with `bytes` through a temporary file in the same
/// directory and a rename. A new file gets the permissions of any file the
/// process creates; a replaced one keeps its own.
fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let mut builder = tempfile::Builder::new();
    builder.prefix(".pixel-perfect-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // Like `File::create`: 0o666 minus the umask.
        builder.permissions(fs::Permissions::from_mode(0o666));
    }
    let mut tmp = builder.tempfile_in(dir)?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    if let Ok(metadata) = fs::metadata(path) {
        fs::set_permissions(tmp.path(), metadata.permissions())?;
    }
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_goes_at_the_end_of_the_front_matter() {
        let text = "---\nname: x\ndescription: y\n---\n# Body\n";
        assert_eq!(
            with_version(text, "1.2.3"),
            "---\nname: x\ndescription: y\nmetadata:\n  pixel-perfect-version: \"1.2.3\"\n---\n# Body\n"
        );
    }

    #[test]
    fn text_without_front_matter_gets_one() {
        assert_eq!(
            with_version("# Body\n", "1.2.3"),
            "---\nmetadata:\n  pixel-perfect-version: \"1.2.3\"\n---\n# Body\n"
        );
    }

    #[test]
    fn installed_files_are_the_sources_and_the_schema() {
        let paths: Vec<_> = files().into_iter().map(|(p, _)| p).collect();
        let mut expected: Vec<_> = SOURCES.iter().map(|&(p, _)| p).collect();
        expected.push(SCHEMA_PATH);
        assert_eq!(paths, expected);
    }
}
