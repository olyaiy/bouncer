mod inventory;
mod output;
mod state;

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
    /// Skip reading and writing the local report cache.
    #[arg(long, global = true)]
    no_cache: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Scan one Skill, or inventory known user and project directories.
    #[command(visible_alias = "check")]
    Scan {
        /// Skill directory or SKILL.md (the whole Skill is inspected).
        path: Option<PathBuf>,
        /// Inventory only this directory of Skills. Repeat for more roots.
        #[arg(long, conflicts_with = "path")]
        root: Vec<PathBuf>,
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
    let cache = if cli.no_cache {
        Cache::default()
    } else {
        Cache::open().unwrap_or_default()
    };
    match &cli.command {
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
