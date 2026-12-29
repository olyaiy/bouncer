use crate::{
    hook::Host,
    integration::{self, Action},
    inventory,
    output::{self, Batch},
    service,
    state::{self, Cache},
};
use anyhow::{Context, Result};
use std::{fs::DirBuilder, os::unix::fs::DirBuilderExt};

pub fn run(
    cli: &crate::Cli,
    selected: &[Host],
    no_hooks: bool,
    no_service: bool,
    no_shell: bool,
    remove: bool,
    cache: Cache,
) -> Result<u8> {
    if !remove {
        crate::policy::Policy::initialize()?;
    }
    let action = if remove {
        Action::Remove
    } else {
        Action::Install
    };
    let shell = if no_shell {
        None
    } else {
        let result = crate::terminal::configure(action)?;
        if !cli.json {
            result.display(action);
        }
        Some(result)
    };
    let mut hooks = vec![];
    if !no_hooks {
        for agent in integration::hosts(selected, action)? {
            let item = integration::configure(agent, action)
                .with_context(|| format!("{} settings", agent.name()))?;
            if !remove {
                let root = match agent {
                    Host::Claude => inventory::claude_dir()?,
                    Host::Codex => state::home()?.join(".agents"),
                };
                DirBuilder::new()
                    .recursive(true)
                    .mode(0o700)
                    .create(root.join("skills"))?;
            }
            if !cli.json {
                item.display();
            }
            hooks.push(item);
        }
    }
    let mut batch = None;
    if !remove {
        if hooks.is_empty() && !cli.json {
            println!(
                "No agent hooks selected or detected. Only monitored folders will be checked."
            );
        }
        let results = Batch::scan(inventory::discover(&inventory::user_roots()?), &cache);
        if !cli.json {
            results.display(cli.verbose);
        }
        batch = Some(results);
    }
    let service = if no_service {
        None
    } else {
        let action = if remove {
            service::Action::Remove
        } else {
            service::Action::Install
        };
        let path = service::apply(action)
            .context("watcher setup failed, use bouncer status to check existing hooks")?;
        if !cli.json {
            println!(
                "Bouncer · Watcher {}",
                if remove {
                    "removed"
                } else {
                    "running · monitoring reports changes after writes"
                }
            );
        }
        Some(path)
    };
    let code = batch.as_ref().map_or(0, Batch::code);
    if cli.json {
        output::json(
            &serde_json::json!({"shell":shell,"hooks":hooks,"inventory":batch,"service_file":service,"removed":remove}),
        )?;
    }
    Ok(code)
}
