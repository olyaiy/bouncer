use anyhow::{Context, Result, ensure};
use bouncer::{ENGINE, Report, Snapshot, scan};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    env,
    fs::{self, DirBuilder, File, OpenOptions},
    io::{Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

pub fn home() -> Result<PathBuf> {
    let home = PathBuf::from(env::var_os("HOME").context("HOME is not set")?);
    ensure!(home.is_absolute(), "HOME must be absolute");
    Ok(home)
}

pub fn root() -> Result<PathBuf> {
    let path = env::var_os("BOUNCER_HOME").map_or(home()?.join(".bouncer"), PathBuf::from);
    ensure!(path.is_absolute(), "BOUNCER_HOME must be absolute");
    Ok(path)
}

pub fn private_dir(path: &Path) -> Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(path)?;
    let meta = fs::symlink_metadata(path)?;
    ensure!(
        meta.is_dir()
            && meta.mode() & 0o077 == 0
            && meta.uid() == rustix::process::geteuid().as_raw(),
        "Bouncer state must be a private directory owned by this user (mode 700)"
    );
    Ok(())
}

pub fn open_regular(path: &Path) -> Result<File> {
    let flags = rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK;
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(flags.bits() as i32)
        .open(path)?;
    ensure!(file.metadata()?.is_file(), "expected a regular file");
    Ok(file)
}

pub fn read_json<T: DeserializeOwned>(path: &Path, limit: u64) -> Result<T> {
    let mut bytes = Vec::new();
    open_regular(path)?
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= limit, "JSON file exceeds limit");
    Ok(serde_json::from_slice(&bytes)?)
}

pub fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    let mut temp = NamedTempFile::new_in(path.parent().context("missing parent directory")?)?;
    serde_json::to_writer(&mut temp, value)?;
    temp.write_all(b"\n")?;
    temp.persist(path)?;
    Ok(())
}

/// Cache only local analysis. Always read and hash the complete input first.
/// A corrupt or unavailable cache degrades to a fresh scan.
#[derive(Default)]
pub struct Cache(Option<PathBuf>);

impl Cache {
    pub fn open() -> Result<Self> {
        let dir = root()?;
        private_dir(&dir)?;
        let reports = dir.join("reports");
        private_dir(&reports)?;
        Ok(Self(Some(reports)))
    }

    pub fn inspect(&self, snapshot: &Snapshot) -> (Report, bool) {
        let Some(dir) = &self.0 else {
            return (scan(snapshot), false);
        };
        let path = dir.join(format!("{}.json", snapshot.digest()));
        if let Ok(report) = read_json::<Report>(&path, 1024 * 1024)
            && report.sha256 == snapshot.digest()
            && report.engine == ENGINE
            && report.files == snapshot.file_count()
            && report.bytes == snapshot.byte_count()
            && report.verdict
                == report
                    .findings
                    .iter()
                    .map(|f| f.severity)
                    .max()
                    .unwrap_or(bouncer::Verdict::Pass)
        {
            return (report, true);
        }
        let report = scan(snapshot);
        let _ = write_json(&path, &report);
        (report, false)
    }
}
