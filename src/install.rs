use crate::{
    inventory,
    output::{Check, json, printable},
    public::{self, Audit, PublicSkill, Signal, valid_name},
    state,
};
use anyhow::{Context, Result, ensure};
use bouncer::{Snapshot, github_snapshot, scan, skill_directory};
use clap::ValueEnum;
use rustix::fs::{CWD, RenameFlags, renameat_with};
use std::{
    fs::{self, DirBuilder, OpenOptions},
    io::Write,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum Agent {
    #[value(alias = "claude-code")]
    Claude,
    Codex,
    Cursor,
    #[value(alias = "gemini-cli")]
    Gemini,
    Opencode,
    Windsurf,
    Pi,
    #[value(alias = "hermes-agent")]
    Hermes,
    Openclaw,
}

impl Agent {
    pub fn destination(self) -> Result<PathBuf> {
        let home = state::home()?;
        Ok(match self {
            Agent::Claude => inventory::claude_dir()?.join("skills"),
            Agent::Codex => home.join(".agents/skills"),
            Agent::Cursor => home.join(".cursor/skills"),
            Agent::Gemini => home.join(".gemini/skills"),
            Agent::Opencode => home.join(".config/opencode/skills"),
            Agent::Windsurf => home.join(".codeium/windsurf/skills"),
            Agent::Pi => home.join(".pi/agent/skills"),
            Agent::Hermes => home.join(".hermes/skills"),
            Agent::Openclaw => home.join(".openclaw/skills"),
        })
    }
}

struct Candidate {
    slug: String,
    snapshot: Snapshot,
    audit: Option<Audit>,
}

impl Candidate {
    fn load(source: &str, offline: bool) -> Result<Self> {
        if source.starts_with("gh:") || source.starts_with("https://") {
            ensure!(!offline, "offline mode requires a local Skill directory");
            let skill = PublicSkill::parse(source)?;
            let url = format!(
                "https://codeload.github.com/{}/tar.gz/{}",
                skill.repo, skill.revision
            );
            let (status, gzip) = public::get(&url, 64 * 1024 * 1024, 30)?;
            ensure!(
                status == 200,
                "could not download public GitHub snapshot (HTTP {status})"
            );
            let snapshot = github_snapshot(&gzip, &skill.slug, skill.folder.as_deref())?;
            // The anonymous public archive contained the requested folder. No
            // identifiers learned from private, local files are sent to skills.sh.
            let audit = skill.audit();
            Ok(Self {
                slug: skill.slug,
                snapshot,
                audit: Some(audit),
            })
        } else {
            let dir = skill_directory(Path::new(source));
            let slug = dir
                .canonicalize()?
                .file_name()
                .and_then(|n| n.to_str())
                .context("expected a Skill directory name")?
                .to_owned();
            ensure!(valid_name(&slug), "invalid Skill directory name");
            Ok(Self {
                slug,
                snapshot: Snapshot::read(dir)?,
                audit: None,
            })
        }
    }
}

// Stage outside the directory searched by agents. Never copy the original
// tree after approval: write the exact bytes held by the scanner.
pub(crate) struct Staged {
    stage: tempfile::TempDir,
    dest: PathBuf,
}

impl Staged {
    pub(crate) fn publish(self) -> Result<PathBuf> {
        renameat_with(
            CWD,
            self.stage.path(),
            CWD,
            &self.dest,
            RenameFlags::NOREPLACE,
        )
        .context("cannot publish Skill without replacing an existing path")?;
        Ok(self.dest)
    }
}

pub(crate) fn stage(root: &Path, slug: &str, snapshot: &Snapshot) -> Result<Staged> {
    ensure!(valid_name(slug), "invalid Skill name");
    let dest = root.join(slug);
    ensure!(
        !dest.try_exists()? && !dest.is_symlink(),
        "destination exists, no files replaced: {dest:?}"
    );
    DirBuilder::new().recursive(true).mode(0o700).create(root)?;
    ensure!(
        !root.is_symlink(),
        "refusing to install through a linked Skill root"
    );
    let stage = tempfile::Builder::new()
        .prefix(".bouncer-stage-")
        .tempdir_in(root.parent().context("invalid destination")?)?;
    write_snapshot(stage.path(), snapshot)?;
    Ok(Staged { stage, dest })
}

pub(crate) fn write_snapshot(dir: &Path, snapshot: &Snapshot) -> Result<()> {
    for (path, entry) in snapshot.files() {
        let file = dir.join(path);
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut handle = OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(if entry.executable { 0o700 } else { 0o600 })
            .open(&file)?;
        handle.write_all(&entry.bytes)?;
    }
    ensure!(
        Snapshot::read(dir)?.digest() == snapshot.digest(),
        "staged files differ from inspected files"
    );
    Ok(())
}

pub fn run(
    cli: &crate::Cli,
    source: &str,
    agent: Option<Agent>,
    expected: Option<&str>,
) -> Result<u8> {
    let policy = crate::policy::Policy::load()?;
    let candidate = Candidate::load(source, cli.offline || policy.offline)?;
    let report = scan(&candidate.snapshot);
    if let Some(expected) = expected {
        ensure!(
            report.sha256.eq_ignore_ascii_case(expected),
            "snapshot digest differs from requested SHA-256, nothing installed"
        );
    }
    let signal = candidate.audit.as_ref().map(Audit::signal);
    let approved = policy.accepts(&report);
    let denied = (report.verdict.denies() && !approved) || signal == Some(Signal::HighRisk);
    let destination = match agent {
        Some(agent) if !denied => {
            Some(stage(&agent.destination()?, &candidate.slug, &candidate.snapshot)?.publish()?)
        }
        _ => None,
    };
    let check = Check {
        path: source.into(),
        cached: false,
        report: Some(report),
        error: None,
    };
    if cli.json {
        json(
            &serde_json::json!({"local":check,"audit":candidate.audit,"signal":signal,
            "version_matched":false,"review_approved":approved,"denied":denied,"installed":destination}),
        )?;
    } else {
        check.display(cli.verbose);
        if let Some(audit) = candidate.audit {
            audit.display();
        }
        if approved {
            println!("Bouncer · Exact review approved by policy");
        }
        if denied {
            println!("Bouncer · Review required · nothing installed");
        } else if let Some(path) = destination {
            println!("Installed {}", printable(&path.to_string_lossy()));
        } else if let Some(r) = check.report {
            println!("Snapshot SHA-256 {}", r.sha256);
        }
    }
    Ok(u8::from(denied))
}
