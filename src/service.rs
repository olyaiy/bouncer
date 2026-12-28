//! Per-user service registration. Neither platform needs root privileges.
use crate::{inventory, output, state, watch};
use anyhow::{Context, Result, ensure};
use clap::ValueEnum;
use std::{
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant},
};
use tempfile::NamedTempFile;

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum Action {
    Install,
    Remove,
    Print,
}

const MARKER: &str = "Managed by Bouncer CLI";

fn paths() -> Result<Vec<(&'static str, String)>> {
    [
        ("HOME", state::home()?),
        ("BOUNCER_HOME", state::root()?),
        ("CLAUDE_CONFIG_DIR", inventory::claude_dir()?),
        ("CODEX_HOME", inventory::codex_dir()?),
    ]
    .into_iter()
    .map(|(k, v)| Ok((k, safe_path(&v)?)))
    .collect()
}

fn safe_path(path: &Path) -> Result<String> {
    let value = path.to_str().context("service paths must be UTF-8")?;
    ensure!(
        path.is_absolute() && !value.chars().any(char::is_control),
        "invalid service path"
    );
    Ok(value.to_owned())
}

fn checked(command: &mut Command) -> Result<()> {
    let out = command
        .output()
        .context("could not contact the service manager")?;
    ensure!(
        out.status.success(),
        "service manager failed: {}",
        String::from_utf8_lossy(&out.stderr).trim()
    );
    Ok(())
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    const LABEL: &str = "dev.getbouncer.watch";
    fn domain() -> String {
        format!("gui/{}", rustix::process::geteuid().as_raw())
    }
    fn launchctl() -> Command {
        Command::new("/bin/launchctl")
    }
    fn xml(s: &str) -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    }
    pub fn path() -> Result<PathBuf> {
        Ok(state::home()?
            .join("Library/LaunchAgents")
            .join(format!("{LABEL}.plist")))
    }
    pub fn render(exe: &str) -> Result<String> {
        let vars = paths()?
            .into_iter()
            .map(|(key, value)| format!("    <key>{key}</key><string>{}</string>\n", xml(&value)))
            .collect::<String>();
        let exe = xml(exe);
        Ok(format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<!-- {MARKER} -->
<plist version="1.0">
<dict>
  <key>Label</key><string>{LABEL}</string>
  <key>ProgramArguments</key><array><string>{exe}</string><string>watch</string></array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
  <key>ThrottleInterval</key><integer>15</integer>
  <key>ProcessType</key><string>Background</string>
  <key>EnvironmentVariables</key><dict>
{vars}  </dict>
</dict>
</plist>
"#
        ))
    }
    pub fn stop() -> Result<()> {
        let name = format!("{}/{LABEL}", domain());
        if launchctl()
            .arg("print")
            .arg(&name)
            .output()?
            .status
            .success()
        {
            checked(launchctl().arg("bootout").arg(&name))?;
        }
        Ok(())
    }
    pub fn start(path: &Path) -> Result<()> {
        checked(launchctl().arg("bootstrap").arg(domain()).arg(path))
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    const LABEL: &str = "bouncer-watch.service";
    fn systemctl() -> Command {
        let mut c = Command::new("/usr/bin/systemctl");
        c.arg("--user");
        c
    }
    pub fn path() -> Result<PathBuf> {
        let config =
            env::var_os("XDG_CONFIG_HOME").map_or(state::home()?.join(".config"), PathBuf::from);
        ensure!(config.is_absolute(), "XDG_CONFIG_HOME must be absolute");
        Ok(config.join("systemd/user").join(LABEL))
    }
    fn quote(s: &str) -> String {
        s.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('%', "%%")
    }
    pub fn render(exe: &str) -> Result<String> {
        ensure!(!exe.contains('$'), "unsupported systemd binary path");
        let exe = quote(exe);
        let vars = paths()?
            .into_iter()
            .map(|(k, v)| format!("Environment=\"{k}={}\"\n", quote(&v)))
            .collect::<String>();
        Ok(format!(
            r#"# {MARKER}
[Unit]
Description=Bouncer agent Skill monitor

[Service]
Type=simple
ExecStart="{exe}" watch
{vars}Restart=on-failure
RestartSec=15
NoNewPrivileges=yes
UMask=0077

[Install]
WantedBy=default.target
"#
        ))
    }
    pub fn stop() -> Result<()> {
        checked(systemctl().args(["disable", "--now", LABEL]))
    }
    pub fn start(_: &Path) -> Result<()> {
        checked(systemctl().arg("daemon-reload"))?;
        checked(systemctl().args(["enable", "--now", LABEL]))
    }
}

fn managed(path: &Path) -> Result<bool> {
    if !path.try_exists()? && !path.is_symlink() {
        return Ok(false);
    }
    let mut text = String::new();
    state::open_regular(path)?
        .take(64 * 1024)
        .read_to_string(&mut text)?;
    ensure!(
        text.lines().take(3).any(|l| l.contains(MARKER)),
        "refusing to change unrelated service file {path:?}"
    );
    Ok(true)
}

fn wait_for_watcher(running: bool) -> Result<()> {
    let start = Instant::now();
    loop {
        if let Ok((active, journal)) = watch::status()
            && active == running
            && (!running || journal.is_some())
        {
            return Ok(());
        }
        ensure!(
            start.elapsed() < Duration::from_secs(12),
            "watcher did not reach the requested state, check bouncer status and try bouncer watch in the foreground"
        );
        thread::sleep(Duration::from_millis(75));
    }
}

pub fn apply(action: Action) -> Result<PathBuf> {
    let path = platform::path()?;
    if managed(&path)? {
        platform::stop()?;
        wait_for_watcher(false)?;
    } else if matches!(action, Action::Install) {
        ensure!(
            !watch::status()?.0,
            "stop the foreground watcher before installing the service"
        );
    }
    if matches!(action, Action::Remove) {
        if path.try_exists()? {
            fs::remove_file(&path)?;
        }
        return Ok(path);
    }
    let content = platform::render(&safe_path(&env::current_exe()?)?)?;
    let parent = path.parent().context("invalid service directory")?;
    fs::create_dir_all(parent)?;
    let mut temp = NamedTempFile::new_in(parent)?;
    temp.write_all(content.as_bytes())?;
    temp.as_file().sync_all()?;
    temp.persist(&path)?;
    platform::start(&path)?;
    wait_for_watcher(true)?;
    Ok(path)
}

pub fn run(action: Action, as_json: bool) -> Result<u8> {
    if matches!(action, Action::Print) {
        let unit = platform::render(&safe_path(&env::current_exe()?)?)?;
        if as_json {
            output::json(&unit)?;
        } else {
            print!("{unit}");
        }
        return Ok(0);
    }
    let path = apply(action)?;
    if as_json {
        output::json(
            &serde_json::json!({"path":path,"installed":matches!(action,Action::Install)}),
        )?;
    } else {
        println!(
            "Bouncer · Watcher service {}",
            if matches!(action, Action::Install) {
                "started"
            } else {
                "removed"
            }
        );
    }
    Ok(0)
}
