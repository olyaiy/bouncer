//! Merge only Bouncer's handlers. Keep backups of the exact original bytes and
//! remove only matching commands, even after edits by other tools.
use crate::{hook::Host, inventory, output, state};
use anyhow::{Context, Result, ensure};
use clap::ValueEnum;
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    env,
    fs::DirBuilder,
    io::{Read, Write},
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
};
use tempfile::NamedTempFile;

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Action {
    Install,
    Remove,
    Status,
}

#[derive(Serialize)]
pub struct Integration {
    pub agent: Host,
    pub settings: PathBuf,
    pub configured: bool,
    pub changed: bool,
    pub backup: Option<PathBuf>,
}

impl Integration {
    pub fn display(&self) {
        let label = if !self.configured {
            "not configured"
        } else if self.agent == Host::Codex {
            "configured · review trust in /hooks"
        } else {
            "configured · check /hooks after restart"
        };
        println!(
            "{} · {} · {}",
            self.agent.name(),
            label,
            output::printable(&self.settings.to_string_lossy())
        );
        if let Some(ref path) = self.backup {
            println!("  Backup {}", output::printable(&path.to_string_lossy()));
        }
    }
}

impl Host {
    fn path(self) -> Result<PathBuf> {
        Ok(match self {
            Self::Claude => inventory::claude_dir()?.join("settings.json"),
            Self::Codex => inventory::codex_dir()?.join("hooks.json"),
        })
    }

    fn groups(self) -> &'static [(&'static str, Option<&'static str>)] {
        match self {
            Self::Claude => &[
                ("PreToolUse", Some("^(Skill|Read|Bash)$")),
                ("PreSkillShellCommand", None),
                ("UserPromptExpansion", None),
            ],
            Self::Codex => &[("PreToolUse", Some("Bash")), ("UserPromptSubmit", None)],
        }
    }

    fn handler(self) -> Result<Value> {
        let exe = env::current_exe()?;
        let path = exe.to_str().context("executable path must be UTF-8")?;
        ensure!(
            !path.chars().any(char::is_control),
            "unsupported executable path"
        );
        let command = format!("{} hook {}", shlex::try_quote(path)?, self.name());
        Ok(json!({"type":"command","command":command,"timeout":10}))
    }

    fn owns(self, handler: &Value) -> bool {
        if handler["type"] != "command" {
            return false;
        }
        let Some(command) = handler["command"].as_str() else {
            return false;
        };
        let Some(args) = shlex::split(command) else {
            return false;
        };
        matches!(args.as_slice(),[exe,cmd,host] if std::path::Path::new(exe).file_name().is_some_and(|s|s=="bouncer") && cmd=="hook" && host==self.name())
    }
}

pub fn hosts(selected: &[Host], action: Action) -> Result<Vec<Host>> {
    if !selected.is_empty() {
        return Ok(selected.to_vec());
    }
    let mut agents = vec![];
    for host in [Host::Claude, Host::Codex] {
        let installed = action == Action::Install
            && env::var_os("PATH").is_some_and(|paths| {
                env::split_paths(&paths)
                    .filter(|p| p.is_absolute())
                    .any(|p| {
                        use std::os::unix::fs::PermissionsExt;
                        p.join(host.name())
                            .metadata()
                            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
                    })
            });
        if installed
            || action == Action::Status
            || host.path()?.parent().is_some_and(|d| d.is_dir())
        {
            agents.push(host);
        }
    }
    Ok(agents)
}

fn original(path: &std::path::Path) -> Result<Option<Vec<u8>>> {
    if !path.try_exists()? && !path.is_symlink() {
        return Ok(None);
    }
    let mut raw = Vec::new();
    state::open_regular(path)?
        .take(2 * 1024 * 1024 + 1)
        .read_to_end(&mut raw)?;
    ensure!(raw.len() <= 2 * 1024 * 1024, "hook settings too large");
    Ok(Some(raw))
}

pub fn configure(agent: Host, action: Action) -> Result<Integration> {
    let path = agent.path()?;
    let raw = original(&path)?;
    let mut settings: Value = match &raw {
        Some(s) => serde_json::from_slice(s)
            .context("expected strict JSON in agent settings, file left unchanged")?,
        None => json!({}),
    };
    let before = settings.clone();
    let handler = agent.handler()?;
    let mut configured = true;
    let mut changed = false;
    let mut backup = None;
    let top = settings
        .as_object_mut()
        .context("expected a settings object")?;
    let hooks = top
        .entry("hooks")
        .or_insert(json!({}))
        .as_object_mut()
        .context("expected hooks object")?;
    for &(event, matcher) in agent.groups() {
        let groups = hooks
            .entry(event)
            .or_insert(json!([]))
            .as_array_mut()
            .context("expected hook group list")?;
        let mut expected = json!({"hooks":[handler.clone()]});
        if let Some(pattern) = matcher {
            expected["matcher"] = json!(pattern);
        }
        let exists = groups.contains(&expected);
        configured &= exists;
        if action == Action::Status || (action == Action::Install && exists) {
            continue;
        }
        for group in groups.iter_mut() {
            if let Some(handlers) = group.get_mut("hooks").and_then(Value::as_array_mut) {
                let n = handlers.len();
                handlers.retain(|h| !agent.owns(h));
                if n > 0 && handlers.is_empty() {
                    *group = Value::Null;
                }
            }
        }
        groups.retain(|g| !g.is_null());
        if action == Action::Install {
            groups.push(expected);
        }
        if groups.is_empty() {
            hooks.remove(event);
        }
    }
    if hooks.is_empty() {
        top.remove("hooks");
    }
    if action != Action::Status && before != settings {
        let parent = path.parent().context("missing settings parent")?;
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(parent)?;
        if let Some(bytes) = &raw {
            let state = state::root()?;
            state::private_dir(&state)?;
            let dir = state.join("backups");
            state::private_dir(&dir)?;
            let name = dir.join(format!("{}-{:x}.json", agent.name(), Sha256::digest(bytes)));
            if !name.try_exists()? {
                let mut copy = NamedTempFile::new_in(&dir)?;
                copy.write_all(bytes)?;
                copy.persist_noclobber(&name)?;
            }
            backup = Some(name);
        }
        let mut tmp = NamedTempFile::new_in(parent)?;
        serde_json::to_writer_pretty(&mut tmp, &settings)?;
        tmp.write_all(b"\n")?;
        tmp.as_file().sync_all()?;
        ensure!(
            original(&path)? == raw,
            "settings changed concurrently, retry"
        );
        if raw.is_none() {
            tmp.persist_noclobber(&path)?;
        } else {
            tmp.persist(&path)?;
        }
        changed = true;
        configured = action == Action::Install;
    }
    Ok(Integration {
        agent,
        settings: path,
        configured,
        changed,
        backup,
    })
}

pub fn run(action: Action, selected: &[Host], as_json: bool) -> Result<u8> {
    let agents = hosts(selected, action)?;
    ensure!(
        !agents.is_empty(),
        "no existing agent directories found, specify --agent claude or --agent codex"
    );
    let mut results = vec![];
    for agent in agents {
        let integration =
            configure(agent, action).with_context(|| format!("{} settings", agent.name()))?;
        if !as_json {
            integration.display();
        }
        results.push(integration);
    }
    if as_json {
        output::json(&results)?;
    }
    Ok(0)
}
