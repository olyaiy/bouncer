//! Read a GitHub snapshot without extracting any untrusted archive paths.
//! First select exactly one Skill directory, then read its regular files.
use crate::{Snapshot, snapshot::Builder};
use anyhow::{Context, Result, ensure};
use flate2::read::GzDecoder;
use std::io::Read;
use tar::Archive;

const MAX_EXPANDED: usize = 128 * 1024 * 1024;
const MAX_ARCHIVE_ENTRIES: usize = 50_000;

/// One bounded expansion for both discovery and inspection of selected Skills.
pub struct GithubArchive {
    tar: Vec<u8>,
    folders: std::collections::BTreeMap<String, String>,
}

impl GithubArchive {
    pub fn read(gzip: &[u8]) -> Result<Self> {
        let mut tar = Vec::new();
        GzDecoder::new(gzip)
            .take(MAX_EXPANDED as u64 + 1)
            .read_to_end(&mut tar)?;
        ensure!(
            tar.len() <= MAX_EXPANDED,
            "repository too large to inspect, scan a local Skill instead"
        );
        let mut folders = std::collections::BTreeMap::new();
        for (n, entry) in Archive::new(tar.as_slice()).entries()?.enumerate() {
            ensure!(n < MAX_ARCHIVE_ENTRIES, "too many repository entries");
            let entry = entry?;
            let name = entry.path_bytes();
            let Some(path) = std::str::from_utf8(&name)?.strip_suffix("/SKILL.md") else {
                continue;
            };
            let (_, relative) = path.split_once('/').unwrap_or((path, ""));
            ensure!(
                folders
                    .insert(relative.into(), format!("{path}/"))
                    .is_none(),
                "duplicate Skill manifest"
            );
        }
        Ok(Self { tar, folders })
    }

    pub fn folders(&self) -> impl Iterator<Item = &str> {
        self.folders.keys().map(String::as_str)
    }

    pub fn snapshot(&self, folder: &str) -> Result<Snapshot> {
        let prefix = self
            .folders
            .get(folder)
            .context("no matching directory with SKILL.md in the public repository")?;
        let mut builder = Builder::default();
        for entry in Archive::new(self.tar.as_slice()).entries()? {
            let entry = entry?;
            let raw = entry.path_bytes().into_owned();
            let Some(path) = std::str::from_utf8(&raw)?.strip_prefix(prefix.as_str()) else {
                continue;
            };
            let kind = entry.header().entry_type();
            if kind.is_dir() {
                continue;
            }
            ensure!(
                kind.is_file(),
                "refusing link or special archive entry {path:?}"
            );
            let executable = entry.header().mode()? & 0o111 != 0;
            builder.add(path, executable, entry)?;
        }
        builder.finish()
    }
}

pub fn github_snapshot(gzip: &[u8], slug: &str, folder: Option<&str>) -> Result<Snapshot> {
    let archive = GithubArchive::read(gzip)?;
    if let Some(folder) = folder {
        return archive.snapshot(folder);
    }
    let mut selected = archive
        .folders()
        .filter(|path| path.rsplit('/').next() == Some(slug));
    let folder = selected
        .next()
        .context("no matching directory with SKILL.md in the public repository")?;
    ensure!(
        selected.next().is_none(),
        "ambiguous Skill name, specify an exact GitHub directory URL"
    );
    archive.snapshot(folder)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::GzEncoder};
    fn fixture(files: &[(&str, tar::EntryType)]) -> Vec<u8> {
        let mut tar = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
        for (name, kind) in files {
            let mut header = tar::Header::new_gnu();
            header.set_size(4);
            header.set_mode(0o644);
            header.set_entry_type(*kind);
            header.set_cksum();
            tar.append_data(&mut header, name, &b"data"[..]).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap()
    }

    #[test]
    fn requires_unique_selection_and_rejects_links() {
        use tar::EntryType::{Regular, Symlink};
        let root = fixture(&[("repo-main/SKILL.md", Regular)]);
        assert_eq!(
            github_snapshot(&root, "repo", Some(""))
                .unwrap()
                .file_count(),
            1
        );
        let manifest = ("repo-main/skills/demo/SKILL.md", Regular);
        let support = ("repo-main/skills/demo/scripts/a", Regular);
        let other = ("repo-main/examples/demo/SKILL.md", Regular);
        let data = fixture(&[manifest, support, other]);
        assert!(github_snapshot(&data, "demo", None).is_err());
        assert_eq!(
            github_snapshot(&data, "demo", Some("skills/demo"))
                .unwrap()
                .file_count(),
            2
        );
        assert!(
            github_snapshot(
                &fixture(&[manifest, ("repo-main/skills/demo/link", Symlink)]),
                "demo",
                None
            )
            .is_err()
        );
        assert!(github_snapshot(&fixture(&[manifest, support, support]), "demo", None).is_err());
        assert!(github_snapshot(b"bad", "demo", None).is_err());
    }
}
