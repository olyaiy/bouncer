//! Trusted, user-scoped configuration. Never search the project or Skill for policy.
use crate::{output, state};
use anyhow::{Result, ensure};
use bouncer::{Report, Snapshot, Verdict, scan};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};
use tempfile::NamedTempFile;

#[derive(Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Policy {
    pub offline: bool,
    pub native_notifications: bool,
    pub allow_agent_overrides: bool,
    pub reviewed_sha256: BTreeSet<String>,
}

impl Policy {
    pub fn load() -> Result<Self> {
        let root = state::root()?;
        let file = root.join("config.json");
        if !file.try_exists()? && !file.is_symlink() {
            return Ok(Self::default());
        }
        state::private_dir(&root)?;
        let policy: Self = state::read_json(&file, 64 * 1024)?;
        ensure!(
            policy
                .reviewed_sha256
                .iter()
                .all(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())),
            "invalid reviewed SHA-256 in config.json"
        );
        Ok(policy)
    }

    pub fn initialize() -> Result<Self> {
        let root = state::root()?;
        state::private_dir(&root)?;
        let config = root.join("config.json");
        if !config.try_exists()? && !config.is_symlink() {
            let mut tmp = NamedTempFile::new_in(root)?;
            serde_json::to_writer_pretty(&mut tmp, &Self::default())?;
            tmp.write_all(b"\n")?;
            tmp.persist_noclobber(config)?;
        }
        Self::load()
    }

    pub fn accepts(&self, r: &Report) -> bool {
        if r.verdict != Verdict::Review {
            return false;
        }
        if self
            .reviewed_sha256
            .iter()
            .any(|s| s.eq_ignore_ascii_case(&r.sha256))
        {
            return true;
        }
        self.allow_agent_overrides
            && state::root().is_ok_and(|root| {
                let file = root.join("reviews").join(&r.sha256);
                state::read_json::<String>(&file, 256).is_ok_and(|engine| engine == r.engine)
            })
    }
}

pub fn approve(path: &Path, sha256: &str, as_json: bool) -> Result<u8> {
    ensure!(
        Policy::load()?.allow_agent_overrides,
        "agent overrides are disabled in the user policy"
    );
    let snapshot = Snapshot::read(path)?;
    ensure!(
        snapshot.digest().eq_ignore_ascii_case(sha256),
        "snapshot has changed, inspect again"
    );
    let report = scan(&snapshot);
    ensure!(
        report.verdict == Verdict::Review,
        "only review findings can be approved"
    );
    let dir = state::root()?.join("reviews");
    state::private_dir(&dir)?;
    state::write_json(&dir.join(&report.sha256), &report.engine)?;
    if as_json {
        output::json(&serde_json::json!({"approved":report.sha256}))?;
    } else {
        println!("Bouncer · Approved review for {}", report.sha256);
    }
    Ok(0)
}

/// Notifications never contain paths, command text or user-provided strings.
pub fn notify() {
    if !Policy::load().is_ok_and(|p| p.native_notifications) {
        return;
    }
    #[cfg(target_os = "macos")]
    let mut cmd = Command::new("/usr/bin/osascript");
    #[cfg(target_os="macos")]
    cmd.args(["-e", r#"display notification "A Skill needs review. Run bouncer status or bouncer scan." with title "Bouncer""#]);
    #[cfg(target_os = "linux")]
    let mut cmd = Command::new("/usr/bin/notify-send");
    #[cfg(target_os = "linux")]
    cmd.args([
        "Bouncer",
        "A Skill needs review. Run bouncer status or bouncer scan.",
    ]);
    if let Ok(mut child) = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}
