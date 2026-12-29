mod add;
mod hook;
mod install;
mod integration;
mod inventory;
mod output;
mod policy;
mod public;
mod service;
mod setup;
mod state;
mod terminal;
mod watch;

use anyhow::Result;
use clap::{Parser, Subcommand};
use output::{Batch, Check, json, printable};
use state::Cache;
use std::{env, path::PathBuf, process::ExitCode};

#[derive(Parser)]
#[command(
    name = "bouncer",
    version,
    about = "Local security checks for AI agent Skills"
)]
struct Cli {
    /// Emit machine-readable JSON.
    #[arg(long, global = true)]
    json: bool,
    /// Show informational findings, full paths and content hashes.
    #[arg(short, long, global = true)]
    verbose: bool,
    /// Deny all Bouncer network requests.
    #[arg(long, global = true)]
    offline: bool,
    /// Skip reading and writing the local report cache.
    #[arg(long, global = true)]
    no_cache: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Transport for checked shell and agent installs.
    #[command(hide = true)]
    Skills {
        #[command(subcommand)]
        action: add::Action,
    },
    /// Approve an exact review result only if agent overrides are enabled.
    Approve {
        path: PathBuf,
        #[arg(long)]
        sha256: String,
    },
    /// Scan installed Skills, configure supported agents, and start a login watcher.
    Init {
        /// Select specific agents instead of detecting existing user settings.
        #[arg(long, value_enum, conflicts_with = "no_hooks")]
        agent: Vec<hook::Host>,
        /// Skip agent settings changes.
        #[arg(long)]
        no_hooks: bool,
        /// Skip registering the per-user background service.
        #[arg(long)]
        no_service: bool,
        /// Skip Bash and Zsh startup file changes.
        #[arg(long)]
        no_shell: bool,
    },
    /// Manage checked Skills commands in Bash or Zsh.
    Shell {
        #[arg(value_enum)]
        action: integration::Action,
    },
    /// Remove managed hooks, terminal integration and the service. Leave Skills, backups and the binary intact.
    Uninstall,
    /// Manage the login watcher (macOS launchd or Linux systemd --user).
    Service {
        #[arg(value_enum)]
        action: service::Action,
    },
    /// Monitor user Skill directories in the foreground. JSON mode emits one object per event.
    Watch {
        #[arg(long)]
        root: Vec<PathBuf>,
    },
    /// Show the watcher, most recent scan and configured hooks.
    Status,
    /// Manage agent hooks. Codex asks for trust in /hooks.
    Hooks {
        #[arg(value_enum)]
        action: integration::Action,
        #[arg(long, value_enum)]
        agent: Vec<hook::Host>,
    },
    #[command(hide = true)]
    Hook { host: hook::Host },
    /// Scan one Skill, or inventory known user and project directories.
    #[command(visible_alias = "check")]
    Scan {
        /// Skill directory or SKILL.md (the whole Skill is inspected).
        path: Option<PathBuf>,
        /// Inventory only this directory of Skills. Repeat for more roots.
        #[arg(long, conflicts_with = "path")]
        root: Vec<PathBuf>,
    },
    /// Retrieve reputation for a public OWNER/REPO/SKILL (not a file scan).
    Audit { id: String },
    /// Inspect a local folder, skills.sh URL, GitHub folder URL or gh:OWNER/REPO/SKILL.
    Preview { source: String },
    /// Inspect then atomically install a Skill for an agent. Never overwrites.
    Install {
        source: String,
        #[arg(long, value_enum)]
        agent: install::Agent,
        /// Require the exact snapshot hash returned by preview.
        #[arg(long)]
        sha256: Option<String>,
    },
    /// Explain all findings for one Skill.
    Inspect { path: PathBuf },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(&cli) {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            let message = format!("{error:#}");
            if cli.json {
                let _ = json(&serde_json::json!({"error":message}));
            } else {
                eprintln!("Bouncer · {}", printable(&message));
            }
            ExitCode::from(2)
        }
    }
}

fn run(cli: &Cli) -> Result<u8> {
    if let Command::Hook { host } = cli.command {
        return hook::run(host);
    }
    let cache = if cli.no_cache {
        Cache::default()
    } else {
        Cache::open().unwrap_or_default()
    };
    match &cli.command {
        Command::Skills {
            action: add::Action::Add(add),
        } => add.run(cli),
        Command::Approve { path, sha256 } => policy::approve(path, sha256, cli.json),
        Command::Init {
            agent,
            no_hooks,
            no_service,
            no_shell,
        } => setup::run(cli, agent, *no_hooks, *no_service, *no_shell, false, cache),
        Command::Shell { action } => {
            let result = terminal::configure(*action)?;
            if cli.json {
                json(&result)?;
            } else {
                result.display(*action);
            }
            Ok(0)
        }
        Command::Uninstall => setup::run(cli, &[], false, false, false, true, cache),
        Command::Service { action } => service::run(*action, cli.json),
        Command::Watch { root } => watch::run(root, cache, cli.json),
        Command::Status => {
            let (running, journal) = watch::status()?;
            let shell = terminal::configure(integration::Action::Status)?;
            let hooks = [hook::Host::Claude, hook::Host::Codex]
                .map(|h| integration::configure(h, integration::Action::Status))
                .into_iter()
                .collect::<Result<Vec<_>>>()?;
            if cli.json {
                json(
                    &serde_json::json!({"running":running,"last_scan":journal,"hooks":hooks,"shell":shell}),
                )?;
            } else {
                println!(
                    "Bouncer · Watcher {}",
                    if running { "running" } else { "stopped" }
                );
                if let Some(j) = journal {
                    println!(
                        "  Last scan · {} roots · {} Skills · {} need attention",
                        j.roots.len(),
                        j.skills.len(),
                        j.attention()
                    );
                    for (path, entry) in &j.skills {
                        if cli.verbose || entry.verdict.is_none_or(bouncer::Verdict::denies) {
                            println!(
                                "  {}  {}",
                                entry.verdict.map_or("incomplete", |v| v.label()),
                                printable(&path.to_string_lossy())
                            );
                        }
                    }
                    for issue in &j.issues {
                        println!("  {}", printable(issue));
                    }
                }
                shell.display(integration::Action::Status);
                for h in hooks {
                    h.display();
                }
            }
            Ok(0)
        }
        Command::Hook { .. } => unreachable!(),
        Command::Hooks { action, agent } => integration::run(*action, agent, cli.json),
        Command::Preview { source } => install::run(cli, source, None, None),
        Command::Install {
            source,
            agent,
            sha256,
        } => install::run(cli, source, Some(*agent), sha256.as_deref()),
        Command::Audit { id } => {
            anyhow::ensure!(
                !cli.offline && !policy::Policy::load()?.offline,
                "audit needs network access"
            );
            let skill = public::PublicSkill::parse(id)?;
            skill.verify_public_repo()?;
            let audit = skill.audit();
            let signal = audit.signal();
            if cli.json {
                json(
                    &serde_json::json!({"id":skill.id(),"version_matched":false,"signal":signal,"audit":audit}),
                )?;
            } else {
                audit.display();
            }
            Ok(match signal {
                public::Signal::NoAlerts => 0,
                public::Signal::Unknown => 2,
                _ => 1,
            })
        }
        Command::Scan {
            path: Some(path), ..
        }
        | Command::Inspect { path } => {
            let result = Check::read(path, &cache);
            if cli.json {
                json(&result)?;
            } else {
                result.display(cli.verbose || matches!(cli.command, Command::Inspect { .. }));
            }
            Ok(result.code())
        }
        Command::Scan { path: None, root } => {
            let mut roots = root.clone();
            if roots.is_empty() {
                roots = inventory::user_roots()?;
                roots.extend(inventory::project_roots(&env::current_dir()?));
            } else {
                for path in &roots {
                    anyhow::ensure!(path.is_dir(), "missing Skill root {path:?}");
                }
            }
            let batch = Batch::scan(inventory::discover(&roots), &cache);
            if cli.json {
                json(&batch)?;
            } else {
                batch.display(cli.verbose);
            }
            Ok(batch.code())
        }
    }
}
