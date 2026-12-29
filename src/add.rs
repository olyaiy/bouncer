//! A narrow, native implementation of the common skills add forms. Never run
//! package manager code or refetch a Skill after checking it.
use crate::{
    install::{self, Agent},
    inventory,
    output::{self, Check},
    policy::Policy,
    public::{self, PublicSkill, Signal, valid_name},
    state,
};
use anyhow::{Context, Result, ensure};
use bouncer::{GithubArchive, Snapshot, scan, skill_directory};
use clap::{Args, Subcommand, ValueEnum};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
};

#[derive(Subcommand)]
pub enum Action {
    #[command(alias = "install")]
    Add(Add),
}

#[derive(Args)]
pub struct Add {
    source: String,
    #[arg(short='s', long="skill",num_args=1..)]
    skills: Vec<String>,
    #[arg(short='a',long="agent",num_args=1..)]
    agents: Vec<String>,
    #[arg(short = 'g', long)]
    global: bool,
    #[arg(short = 'l', long)]
    list: bool,
    #[arg(long)]
    all: bool,
    #[arg(short = 'y', long)]
    yes: bool,
    #[arg(long)]
    copy: bool,
}

const COLLECTIONS: [&str; 4] = [
    "skills",
    ".agents/skills",
    ".claude/skills",
    ".codex/skills",
];

enum Source {
    Local(PathBuf),
    Github(PublicSkill, GithubArchive, bool),
}

impl Source {
    fn load(raw: &str, offline: bool) -> Result<Self> {
        let input = raw.trim_end_matches('/');
        if raw.starts_with(['.', '/']) || (!raw.contains('/') && Path::new(raw).exists()) {
            let dir = skill_directory(Path::new(raw)).canonicalize()?;
            ensure!(dir.is_dir(), "expected a local Skill or collection");
            return Ok(Self::Local(dir));
        }
        ensure!(!offline, "offline mode requires a local directory");
        let source = if input.starts_with("https://") || input.starts_with("gh:") {
            input.to_owned()
        } else {
            ensure!(
                input.split('/').count() == 2,
                "use owner/repo, a GitHub or skills.sh URL, or ./local-path"
            );
            format!("gh:{input}")
        };
        let skill = if let Some((repo, suffix)) = source.rsplit_once('@') {
            ensure!(
                repo.starts_with("gh:") && repo.matches('/').count() == 1 && valid_name(suffix),
                "unsupported source suffix"
            );
            let mut skill = PublicSkill::parse(repo)?;
            if (suffix.len() == 40 && suffix.bytes().all(|b| b.is_ascii_hexdigit()))
                || suffix
                    .strip_prefix('v')
                    .is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit()))
            {
                skill.revision = suffix.into();
            } else {
                skill.slug = suffix.into();
                skill.folder = None;
            }
            skill
        } else {
            PublicSkill::parse(&source)?
        };
        let collection = skill.folder.as_deref() == Some("") && !input.ends_with("/SKILL.md");
        let (code, body) = public::get(
            &format!(
                "https://codeload.github.com/{}/tar.gz/{}",
                skill.repo, skill.revision
            ),
            64 * 1024 * 1024,
            30,
        )?;
        ensure!(
            code == 200,
            "could not fetch public repository (HTTP {code}). Use ./path for a local checkout"
        );
        Ok(Self::Github(skill, GithubArchive::read(&body)?, collection))
    }

    fn folders(&self) -> Result<BTreeMap<String, String>> {
        let mut found = BTreeMap::new();
        let mut insert = |name: &str, folder: &str| -> Result<()> {
            ensure!(valid_name(name), "unsupported Skill folder name {name:?}");
            ensure!(
                found.insert(name.to_owned(), folder.to_owned()).is_none(),
                "duplicate Skill {name}, specify an exact folder"
            );
            Ok(())
        };
        match self {
            Self::Local(dir) => {
                if dir.join("SKILL.md").try_exists()? {
                    insert(
                        dir.file_name()
                            .and_then(|n| n.to_str())
                            .context("invalid folder")?,
                        "",
                    )?;
                } else {
                    let mut roots = Vec::new();
                    for folder in COLLECTIONS {
                        let path = dir.join(folder);
                        if path.is_dir() {
                            ensure!(path.canonicalize()? == path, "linked collection");
                            roots.push(path);
                        }
                    }
                    if roots.is_empty() {
                        roots.push(dir.clone())
                    }
                    let mut count = 0;
                    for root in roots {
                        for entry in fs::read_dir(root)? {
                            count += 1;
                            ensure!(count <= 4096, "too many entries");
                            let entry = entry?;
                            let path = entry.path();
                            if path.is_dir() && path.join("SKILL.md").try_exists()? {
                                ensure!(!path.is_symlink(), "linked Skill in collection");
                                insert(
                                    entry.file_name().to_str().context("invalid folder")?,
                                    path.strip_prefix(dir)?.to_str().context("invalid path")?,
                                )?;
                            }
                        }
                    }
                }
            }
            Self::Github(skill, archive, collection) => {
                let folders = archive.folders().collect::<Vec<_>>();
                let explicit = skill.folder.as_deref().filter(|_| !collection);
                let single = skill.folder.is_none();
                let conventional = folders.iter().any(|s| {
                    s.rsplit_once('/')
                        .is_some_and(|(p, _)| COLLECTIONS.contains(&p))
                });
                for folder in folders {
                    let name = folder
                        .rsplit('/')
                        .next()
                        .filter(|n| !n.is_empty())
                        .unwrap_or(&skill.slug);
                    let wanted = if let Some(path) = explicit {
                        path == folder
                    } else if single {
                        name == skill.slug
                    } else if conventional {
                        folder
                            .rsplit_once('/')
                            .is_some_and(|(p, _)| COLLECTIONS.contains(&p))
                    } else {
                        !folder.contains('/')
                    };
                    if wanted {
                        insert(name, folder)?;
                    }
                }
            }
        }
        ensure!(!found.is_empty(), "no supported Skill directories found");
        Ok(found)
    }

    fn read(&self, folder: &str) -> Result<Snapshot> {
        match self {
            Self::Local(dir) => Snapshot::read(dir.join(folder)),
            Self::Github(_, archive, _) => archive.snapshot(folder),
        }
    }
}

impl Add {
    fn roots(&self) -> Result<BTreeSet<PathBuf>> {
        let mut roots = BTreeSet::new();
        let cwd = env::current_dir()?;
        let mut agents = Vec::new();
        if self.all || self.agents.iter().any(|a| a == "*") {
            agents.extend_from_slice(Agent::value_variants());
        } else if self.agents.is_empty() {
            for agent in Agent::value_variants() {
                let dest = agent.destination()?;
                if dest.parent().is_some_and(Path::is_dir)
                    || (matches!(agent, Agent::Codex) && inventory::codex_dir()?.is_dir())
                {
                    agents.push(*agent)
                }
            }
            if agents.is_empty() {
                agents.push(Agent::Codex)
            }
        } else {
            for name in &self.agents {
                agents.push(
                    Agent::from_str(name, false)
                        .map_err(|_| anyhow::anyhow!("unsupported agent {name:?}"))?,
                );
            }
        }
        for agent in agents {
            let root = if self.global {
                if matches!(agent, Agent::Pi) {
                    state::home()?.join(".agents/skills")
                } else {
                    agent.destination()?
                }
            } else {
                cwd.join(match agent {
                    Agent::Claude => ".claude/skills",
                    Agent::Windsurf => ".windsurf/skills",
                    Agent::Hermes => ".hermes/skills",
                    Agent::Openclaw => "skills",
                    _ => ".agents/skills",
                })
            };
            let base = if self.global {
                state::home()?
            } else {
                cwd.clone()
            };
            for parent in root.ancestors().take_while(|p| *p != base) {
                ensure!(
                    !parent.is_symlink(),
                    "linked installation directory {parent:?}"
                );
            }
            roots.insert(root);
        }
        Ok(roots)
    }

    pub fn run(&self, cli: &crate::Cli) -> Result<u8> {
        let policy = Policy::load()?;
        let source = Source::load(&self.source, cli.offline || policy.offline)?;
        let mut folders = source.folders()?;
        if !self.skills.is_empty() && !self.skills.iter().any(|s| s == "*") {
            for name in &self.skills {
                ensure!(folders.contains_key(name), "no Skill named {name:?}");
            }
            folders.retain(|name, _| self.skills.contains(name));
        }
        if self.list {
            if cli.json {
                output::json(&folders.keys().collect::<Vec<_>>())?
            } else {
                for name in folders.keys() {
                    println!("{name}");
                }
            }
            return Ok(0);
        }
        if folders.len() > 1
            && self.skills.is_empty()
            && !self.yes
            && !self.all
            && !cli.json
            && io::stdin().is_terminal()
            && io::stdout().is_terminal()
        {
            println!(
                "Available Skills · {}",
                folders.keys().cloned().collect::<Vec<_>>().join(", ")
            );
            print!("Select names separated by spaces, or press Return for all: ");
            io::stdout().flush()?;
            let mut answer = String::new();
            ensure!(
                io::stdin().read_line(&mut answer)? > 0,
                "selection cancelled"
            );
            let selected = answer.split_whitespace().collect::<BTreeSet<_>>();
            if !selected.is_empty() {
                ensure!(
                    selected.iter().all(|name| folders.contains_key(*name)),
                    "unknown Skill selection"
                );
                folders.retain(|name, _| selected.contains(name.as_str()));
            }
        }
        let count = folders.len();
        ensure!(count <= 64, "select at most 64 Skills with --skill");
        let roots = self.roots()?;
        let temp = tempfile::tempdir()?;
        let mut bytes = 0;
        let mut reports = Vec::new();
        let mut denied = false;
        let mut eligible = BTreeSet::new();
        if !cli.json {
            println!(
                "Bouncer · Checking {count} Skill{}",
                if count == 1 { "" } else { "s" }
            );
        }
        for (name, folder) in &folders {
            let snapshot = source.read(folder)?;
            bytes += snapshot.byte_count();
            ensure!(bytes <= 128 * 1024 * 1024, "selection too large");
            let dir = temp.path().join(name);
            fs::create_dir(&dir)?;
            install::write_snapshot(&dir, &snapshot)?;
            let report = scan(&Snapshot::read(&dir)?);
            let approved = policy.accepts(&report);
            let stop = report.verdict.denies() && !approved;
            denied |= stop;
            if !stop {
                eligible.insert(name.as_str());
            }
            let check = Check {
                path: name.into(),
                cached: false,
                report: Some(report),
                error: None,
            };
            if !cli.json && (stop || approved || cli.verbose) {
                check.display(cli.verbose);
                if approved {
                    println!("Bouncer · Exact review approved by policy");
                }
            }
            reports.push(check);
        }
        let mut signals = BTreeMap::new();
        if let Source::Github(repo, _, _) = &source {
            let names = folders.keys().collect::<Vec<_>>();
            for chunk in names.chunks(4) {
                std::thread::scope(|scope| {
                    let tasks = chunk
                        .iter()
                        .map(|name| {
                            let mut skill = repo.clone();
                            skill.slug = (**name).clone();
                            (name, scope.spawn(move || skill.audit().signal()))
                        })
                        .collect::<Vec<_>>();
                    for (name, task) in tasks {
                        let signal = task.join().unwrap_or(Signal::Unknown);
                        if signal == Signal::HighRisk {
                            denied = true;
                            eligible.remove(name.as_str());
                            if !cli.json {
                                println!("Bouncer · {name} · High-risk partner report");
                            }
                        }
                        signals.insert(*name, signal);
                    }
                });
            }
            if !cli.json {
                for (name, signal) in &signals {
                    if matches!(signal, Signal::Warning | Signal::Unknown) {
                        println!(
                            "skills.sh · {name} · {}",
                            if *signal == Signal::Warning {
                                "warning"
                            } else {
                                "reputation unknown"
                            }
                        );
                    }
                }
            }
        }
        let mut installed = Vec::new();
        if !denied {
            // Prepare every destination before the first no-replace rename.
            let mut stages = Vec::new();
            for (name, check) in folders.keys().zip(&reports) {
                let snapshot = Snapshot::read(temp.path().join(name))?;
                ensure!(
                    snapshot.digest() == check.report.as_ref().unwrap().sha256,
                    "staged Skill changed"
                );
                for root in &roots {
                    stages.push(install::stage(root, name, &snapshot)?);
                }
            }
            for stage in stages {
                installed.push(stage.publish()?);
            }
        }
        if cli.json {
            output::json(
                &serde_json::json!({"checks":reports,"signals":signals,"denied":denied,"installed":installed}),
            )?;
        } else if denied {
            println!("Bouncer · Review required · nothing installed.");
            if !eligible.is_empty() {
                println!(
                    "To install only the allowed Skills, add --skill {}",
                    eligible.into_iter().collect::<Vec<_>>().join(" ")
                );
            }
        } else {
            let pass = reports
                .iter()
                .filter(|c| {
                    c.report
                        .as_ref()
                        .is_some_and(|r| r.verdict == bouncer::Verdict::Pass)
                })
                .count();
            if pass == count && signals.values().all(|s| *s == Signal::NoAlerts) {
                println!("Bouncer · {pass} passed · no threats detected");
            } else {
                println!("Bouncer · {count} allowed · {pass} passed without local findings");
            }
            println!("Bouncer · installation complete");
            for path in installed {
                println!("  {}", output::printable(&path.to_string_lossy()));
            }
        }
        Ok(u8::from(denied))
    }
}
