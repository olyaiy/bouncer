//! Take a bounded copy before analysis. Resolve a linked Skill directory once
//! (common with package managers), but never follow links inside the Skill.
use anyhow::{Context, Result, bail, ensure};
use rustix::fs::{self, AtFlags, Dir, FileType, Mode, OFlags};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::File,
    io::Read,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

pub const MAX_ENTRIES: usize = 2048;
pub const MAX_FILE: usize = 16 * 1024 * 1024;
pub const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_DEPTH: usize = 24;
const OPEN: OFlags = OFlags::RDONLY
    .union(OFlags::NOFOLLOW)
    .union(OFlags::NONBLOCK)
    .union(OFlags::CLOEXEC);

#[derive(Debug)]
pub struct SkillFile {
    pub bytes: Vec<u8>,
    pub executable: bool,
}

#[derive(Debug)]
pub struct Snapshot {
    pub(crate) files: BTreeMap<String, SkillFile>,
    pub(crate) bytes: usize,
    pub(crate) digest: String,
}

/// Validate path components before using names from either a directory or an archive.
pub(crate) fn valid_path(path: &str) -> bool {
    !path.contains('\\')
        && !path.chars().any(|c| {
            c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        && path.len() <= 4096
        && path.split('/').count() <= MAX_DEPTH
        && path.split('/').all(|s| {
            !matches!(s, "" | "." | "..") && s.len() <= 255 && !s.eq_ignore_ascii_case(".git")
        })
}

#[derive(Default)]
pub(crate) struct Builder {
    files: BTreeMap<String, SkillFile>,
    size: usize,
    entries: usize,
}

impl Builder {
    pub(crate) fn add(&mut self, path: &str, executable: bool, source: impl Read) -> Result<()> {
        self.count(path)?;
        let limit = MAX_FILE.min(MAX_BYTES - self.size);
        let mut bytes = Vec::new();
        source.take(limit as u64 + 1).read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() <= limit,
            "file or Skill exceeds scan size limit at {path:?}"
        );
        self.size += bytes.len();
        ensure!(
            self.files
                .insert(path.to_owned(), SkillFile { bytes, executable })
                .is_none(),
            "duplicate file {path:?}"
        );
        Ok(())
    }

    fn count(&mut self, path: &str) -> Result<()> {
        ensure!(valid_path(path), "unsupported Skill path {path:?}");
        self.entries += 1;
        ensure!(self.entries <= MAX_ENTRIES, "too many entries in Skill");
        Ok(())
    }

    fn visit(&mut self, dir: &File, prefix: &str) -> Result<()> {
        let before = stamp(dir)?;
        for entry in Dir::read_from(dir)? {
            let entry = entry?;
            let name = entry.file_name().to_str().context("non-UTF-8 filename")?;
            if matches!(name, "." | "..") || (prefix.is_empty() && name == ".git") {
                continue;
            }
            let path = format!("{prefix}{name}");
            let stat = fs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW)?;
            match FileType::from_raw_mode(stat.st_mode) {
                FileType::Directory => {
                    self.count(&path)?;
                    let sub = File::from(fs::openat(
                        dir,
                        name,
                        OPEN | OFlags::DIRECTORY,
                        Mode::empty(),
                    )?);
                    self.visit(&sub, &format!("{path}/"))?;
                }
                FileType::RegularFile => {
                    let file = File::from(fs::openat(dir, name, OPEN, Mode::empty())?);
                    let meta = file.metadata()?;
                    ensure!(meta.is_file(), "type changed while scanning {path:?}");
                    let before = stamp(&file)?;
                    self.add(&path, meta.mode() & 0o111 != 0, &file)?;
                    ensure!(
                        stamp(&file)? == before,
                        "file changed while scanning {path:?}"
                    );
                }
                _ => bail!("refusing link or special file {path:?}"),
            }
        }
        ensure!(stamp(dir)? == before, "directory changed during scan");
        Ok(())
    }

    pub(crate) fn finish(self) -> Result<Snapshot> {
        let manifest = self
            .files
            .get("SKILL.md")
            .context("expected SKILL.md at Skill root")?;
        ensure!(
            !manifest.bytes.iter().all(u8::is_ascii_whitespace),
            "empty SKILL.md"
        );
        let mut hash = Sha256::new();
        hash.update(b"bouncer-snapshot-v1\0");
        for (path, file) in &self.files {
            hash.update((path.len() as u64).to_be_bytes());
            hash.update(path.as_bytes());
            hash.update([file.executable as u8]);
            hash.update((file.bytes.len() as u64).to_be_bytes());
            hash.update(&file.bytes);
        }
        Ok(Snapshot {
            files: self.files,
            bytes: self.size,
            digest: format!("{:x}", hash.finalize()),
        })
    }
}

fn stamp(file: &File) -> Result<(u64, i64, i64, i64, i64)> {
    let m = file.metadata()?;
    Ok((
        m.len(),
        m.mtime(),
        m.mtime_nsec(),
        m.ctime(),
        m.ctime_nsec(),
    ))
}

impl Snapshot {
    /// A directory or its SKILL.md. A file argument never narrows inspection to the manifest.
    pub fn read(path: impl AsRef<Path>) -> Result<Self> {
        let dir = skill_directory(path.as_ref());
        let resolved = dir
            .canonicalize()
            .context("cannot resolve Skill directory")?;
        let root = File::from(fs::open(
            &resolved,
            OPEN | OFlags::DIRECTORY,
            Mode::empty(),
        )?);
        let mut builder = Builder::default();
        builder.visit(&root, "")?;
        let end = dir.metadata()?;
        let start = root.metadata()?;
        ensure!(
            (start.dev(), start.ino()) == (end.dev(), end.ino()),
            "Skill directory replaced during scan"
        );
        builder.finish()
    }

    /// Inspect untrusted bytes from a caller such as a registry, without writing them to disk.
    pub fn from_files(files: impl IntoIterator<Item = (String, SkillFile)>) -> Result<Self> {
        let mut builder = Builder::default();
        for (path, file) in files {
            builder.add(&path, file.executable, file.bytes.as_slice())?;
        }
        builder.finish()
    }

    pub fn files(&self) -> &BTreeMap<String, SkillFile> {
        &self.files
    }

    pub fn file_count(&self) -> usize {
        self.files.len()
    }

    pub fn byte_count(&self) -> usize {
        self.bytes
    }

    pub fn digest(&self) -> &str {
        &self.digest
    }
}

pub fn skill_directory(path: &Path) -> PathBuf {
    if path.file_name().is_some_and(|n| n == "SKILL.md") && !path.is_dir() {
        return path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
            .to_owned();
    }
    path.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::{fs::symlink, net::UnixListener},
    };
    use tempfile::tempdir;

    #[test]
    fn digest_covers_support_files_and_names() -> Result<()> {
        let d = tempdir()?;
        let root = d.path();
        fs::write(root.join("SKILL.md"), "hi")?;
        fs::write(root.join("abc"), "d")?;
        let original = Snapshot::read(root.join("SKILL.md"))?;
        fs::remove_file(root.join("abc"))?;
        fs::write(root.join("ab"), "cd")?;
        assert_ne!(original.digest(), Snapshot::read(root)?.digest());
        fs::write(root.join("ab"), "de")?;
        let changed = Snapshot::read(root)?;
        let link = root.with_extension("link");
        symlink(root, &link)?;
        let linked = Snapshot::read(&link);
        fs::remove_file(link)?;
        assert_eq!(changed.digest(), linked?.digest());
        Ok(())
    }

    #[test]
    fn refuses_incomplete_or_unsafe_input() -> Result<()> {
        let d = tempdir()?;
        assert!(Snapshot::read(d.path()).is_err());
        let path = d.path().join("SKILL.md");
        fs::write(&path, " ")?;
        assert!(Snapshot::read(d.path()).is_err());
        fs::write(&path, "ok")?;
        let link = d.path().join("link");
        symlink(&path, &link)?;
        assert!(Snapshot::read(d.path()).is_err());
        fs::remove_file(link)?;
        let _listener = UnixListener::bind(d.path().join("socket"))?;
        assert!(Snapshot::read(d.path()).is_err());
        Ok(())
    }

    #[test]
    fn validates_names_and_enforces_limits() -> Result<()> {
        for path in [
            "",
            "/a",
            "a//b",
            "..",
            "../bad",
            "a/../bad",
            "./a",
            "a\\b",
            ".GiT/config",
            "a\n",
            "abc\u{202e}",
        ] {
            assert!(!valid_path(path));
        }
        let mut b = Builder::default();
        b.add("SKILL.md", false, b"hi".as_slice())?;
        assert!(b.add("SKILL.md", false, b"dup".as_slice()).is_err());
        let mut b = Builder::default();
        assert!(b.add("big", false, std::io::repeat(0)).is_err());
        Ok(())
    }
}
