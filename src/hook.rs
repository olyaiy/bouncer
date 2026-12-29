//! Synchronous checks for the subset of host events we can recognize reliably.
//! Never execute a proposed command or echo the prompt back to the agent.
use crate::{
    inventory, output,
    public::valid_name,
    state::{self, Cache},
};
use anyhow::{Result, ensure};
use bouncer::Snapshot;
use clap::ValueEnum;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::LazyLock,
};

#[derive(Debug, Clone, Copy, ValueEnum, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Host {
    Claude,
    Codex,
}

impl Host {
    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }
}

#[derive(Deserialize)]
struct Event {
    hook_event_name: String,
    cwd: PathBuf,
    #[serde(default)]
    tool_name: String,
    #[serde(default)]
    tool_input: Value,
    #[serde(default)]
    command_name: String,
    #[serde(default)]
    command_source: String,
    #[serde(default)]
    prompt: String,
}

const INCOMPLETE: &str =
    "Bouncer could not fully inspect the Skill. Run bouncer scan locally before continuing.";
const MAX_INPUT: u64 = 4 * 1024 * 1024;

pub fn run(host: Host) -> Result<u8> {
    let mut data = Vec::new();
    io::stdin()
        .lock()
        .take(MAX_INPUT + 1)
        .read_to_end(&mut data)?;
    let Ok(event) = serde_json::from_slice::<Event>(&data) else {
        eprintln!("Bouncer could not parse the hook event.");
        return Ok(2);
    };
    if data.len() as u64 > MAX_INPUT {
        eprintln!("Bouncer hook event too large.");
        return Ok(2);
    }
    let response = decide(host, &event).unwrap_or_else(|_| deny(&event, INCOMPLETE));
    output::json(&response)?;
    Ok(0)
}

fn deny(event: &Event, reason: &str) -> Value {
    match event.hook_event_name.as_str() {
        "PreToolUse" | "PreSkillShellCommand" => json!({
            "hookSpecificOutput":{"hookEventName":event.hook_event_name,
            "permissionDecision":"deny","permissionDecisionReason":reason}
        }),
        _ => json!({"decision":"block","reason":reason}),
    }
}

fn decide(host: Host, event: &Event) -> Result<Value> {
    let mut names = BTreeSet::new();
    let mut paths = BTreeSet::new();
    let args = &event.tool_input;
    let mut invoked = false;
    match (
        host,
        event.hook_event_name.as_str(),
        event.tool_name.as_str(),
    ) {
        (Host::Claude, "PreToolUse", "Skill") => {
            invoked = true;
            if let Some(s) = args["skill"].as_str() {
                names.insert(s.trim_start_matches('/').to_owned());
            }
        }
        (Host::Claude, "UserPromptExpansion" | "PreSkillShellCommand", _) => {
            if event.command_source == "builtin" {
                return Ok(json!({}));
            }
            invoked = true;
            names.insert(event.command_name.clone());
        }
        (Host::Codex, "UserPromptSubmit", _) => {
            if !event.prompt.contains(['$', '@']) && !event.prompt.contains("SKILL.md") {
                return Ok(json!({}));
            }
            static MENTION: LazyLock<Regex> = LazyLock::new(|| {
                Regex::new(r"(?:^|[\s\[])[@$]([a-zA-Z0-9_-][a-zA-Z0-9._-]{0,127})").unwrap()
            });
            for cap in MENTION.captures_iter(&event.prompt).take(65) {
                names.insert(cap[1].trim_end_matches('.').to_string());
            }
            // Codex's picker can send a markdown link to the manifest.
            static LINK: LazyLock<Regex> =
                LazyLock::new(|| Regex::new(r"\]\(([^)\n]{1,4096}/SKILL\.md)\)").unwrap());
            for cap in LINK.captures_iter(&event.prompt).take(65) {
                paths.insert(cap[1].to_owned());
            }
        }
        (Host::Claude, "PreToolUse", "Read") => {
            if let Some(file) = args["file_path"].as_str() {
                paths.insert(file.to_owned());
            }
        }
        (_, "PreToolUse", "Bash") => {
            let command = args["command"].as_str().unwrap_or_default();
            if !command.contains("skill")
                && !command.contains("SKILL.md")
                && !event.cwd.to_string_lossy().contains("/skills/")
            {
                return Ok(json!({}));
            }
            if installer(command) {
                if let Some(rewritten) = checked_add(command)? {
                    let mut input = args.clone();
                    input["command"] = json!(rewritten);
                    let mut response = json!({"hookSpecificOutput":{"hookEventName":"PreToolUse","updatedInput":input}});
                    // Codex requires allow with updatedInput. Claude can apply
                    // its normal permissions to the replacement without it.
                    if host == Host::Codex {
                        response["hookSpecificOutput"]["permissionDecision"] = json!("allow");
                    }
                    return Ok(response);
                }
                return Ok(deny(
                    event,
                    "Bouncer paused an unsupported installer. Run a standalone npx skills add OWNER/REPO --skill NAME command without shell operators.",
                ));
            }
            if let Some(tokens) = shlex::split(command) {
                for token in tokens {
                    if token.contains("skills/")
                        || token.contains("SKILL.md")
                        || event.cwd.to_string_lossy().contains("/skills/")
                    {
                        paths.insert(token.trim_end_matches([';', ')']).to_owned());
                        ensure!(paths.len() <= 64, "too many paths");
                    }
                }
            }
        }
        _ => return Ok(json!({})),
    }
    if names.is_empty() && paths.is_empty() {
        return Ok(json!({}));
    }
    ensure!(
        event.cwd.is_absolute() && names.len() + paths.len() <= 64,
        "invalid hook arguments"
    );
    let mut roots = match host {
        Host::Claude => vec![inventory::claude_dir()?.join("skills")],
        Host::Codex => vec![
            inventory::codex_dir()?.join("skills"),
            state::home()?.join(".agents/skills"),
        ],
    };
    for parent in event.cwd.ancestors() {
        match host {
            Host::Claude => roots.push(parent.join(".claude/skills")),
            Host::Codex => {
                roots.push(parent.join(".agents/skills"));
                roots.push(parent.join(".codex/skills"));
            }
        }
        if parent.join(".git").exists() {
            break;
        }
    }
    let mut targets = BTreeSet::new();
    for name in &names {
        if !valid_name(name) {
            continue;
        }
        for root in &roots {
            let candidate = root.join(name);
            if candidate.join("SKILL.md").try_exists()?
                || candidate.is_symlink()
                || candidate.join("SKILL.md").is_symlink()
            {
                targets.insert(candidate);
            }
        }
    }
    if !names.is_empty() && (host == Host::Codex || targets.is_empty()) {
        // Include nested synced Skills. Codex may expose a frontmatter name.
        let inventory = inventory::discover(&roots);
        for path in inventory.skills {
            if path
                .file_name()
                .and_then(|v| v.to_str())
                .is_some_and(|s| names.contains(s))
                || (host == Host::Codex
                    && manifest_name(&path).is_some_and(|name| names.contains(&name)))
            {
                targets.insert(path);
            }
        }
    }
    if !paths.is_empty() {
        roots.extend(inventory::user_roots()?);
        roots.extend(inventory::project_roots(&event.cwd));
        let home = state::home()?;
        for raw in paths {
            let path = if let Some(tail) = ["~/", "$HOME/", "\u{24}{HOME}/"]
                .iter()
                .find_map(|prefix| raw.strip_prefix(prefix))
            {
                home.join(tail)
            } else {
                event.cwd.join(raw)
            };
            if let Some(dir) = containing_skill(&path, &roots) {
                targets.insert(dir);
            }
        }
    }
    if targets.is_empty() {
        return Ok(json!({}));
    }
    ensure!(targets.len() <= 24, "too many matching Skills");
    let policy = crate::policy::Policy::load()?;
    let cache = Cache::open().unwrap_or_default();
    let mut files = 0;
    for target in targets {
        let snapshot = Snapshot::read(&target)?;
        let (r, _) = cache.inspect(&snapshot);
        files += r.files;
        if !policy.accepts(&r)
            && let Some(f) = r.findings.iter().find(|f| f.severity.denies())
        {
            crate::policy::notify();
            let label = if f.path == "SKILL.md" {
                "SKILL.md"
            } else {
                "a supporting file"
            };
            let location = f.line.map(|n| format!(", line {n}")).unwrap_or_default();
            // Report only a constrained label. A file or prompt can contain
            // untrusted natural-language instructions or control sequences.
            let slug = target
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|s| valid_name(s))
                .unwrap_or("unnamed");
            let reason = format!(
                "Bouncer denied this Skill ({slug}). {} in {label}{location} ({}). Run bouncer inspect on the Skill directory for details. Snapshot {}.",
                f.title,
                f.rule,
                &r.sha256[..12]
            );
            return Ok(deny(event, &reason));
        }
    }
    if invoked && event.hook_event_name != "PreSkillShellCommand" {
        let unit = if files == 1 { "file" } else { "files" };
        return Ok(
            json!({"systemMessage":format!("Bouncer · {files} {unit} checked · No blocking findings")}),
        );
    }
    Ok(json!({}))
}

fn manifest_name(dir: &Path) -> Option<String> {
    let mut bytes = Vec::new();
    state::open_regular(&dir.join("SKILL.md"))
        .ok()?
        .take(8192)
        .read_to_end(&mut bytes)
        .ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let mut lines = text.lines();
    if lines.next()?.trim() != "---" {
        return None;
    }
    lines.take_while(|s| s.trim() != "---").find_map(|line| {
        line.strip_prefix("name:")
            .map(|s| s.trim().trim_matches(['\'', '"']).to_owned())
    })
}

fn containing_skill(path: &Path, roots: &[PathBuf]) -> Option<PathBuf> {
    // Match both the lexical install path (including linked Skills) and the
    // canonical path, which may include /private on macOS.
    let canonical = path.canonicalize().ok();
    for candidate in [Some(path), canonical.as_deref()].into_iter().flatten() {
        for root in roots {
            if candidate.starts_with(root) {
                return candidate
                    .ancestors()
                    .take_while(|p| *p != root)
                    .find(|p| p.join("SKILL.md").is_file() || p.join("SKILL.md").is_symlink())
                    .map(Path::to_owned);
            }
        }
    }
    None
}

fn installer(command: &str) -> bool {
    static INSTALLER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?m)(?:^|[;&|\n])\s*(?:(?:npx|bunx|pnpm\s+dlx|yarn\s+dlx)\s+(?:-y\s+|--yes\s+)?)?skills(?:@[\w.-]+)?\s+(?:add|install|use|update)\b"
    ).unwrap()
    });
    INSTALLER.is_match(command)
}

// Only rewrite one literal command. Never splice shell syntax into the replacement.
fn checked_add(command: &str) -> Result<Option<String>> {
    if !command
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || b" -_./:=+%@'\"*".contains(&c))
    {
        return Ok(None);
    }
    let Some(tokens) = shlex::split(command) else {
        return Ok(None);
    };
    let args = tokens.iter().map(String::as_str).collect::<Vec<_>>();
    let tail = match args.as_slice() {
        ["npx" | "bunx", "-y" | "--yes", rest @ ..]
        | ["pnpm" | "yarn", "dlx", rest @ ..]
        | ["npx" | "bunx", rest @ ..] => rest,
        rest => rest,
    };
    let [
        "skills" | "skills@latest",
        verb @ ("add" | "install"),
        params @ ..,
    ] = tail
    else {
        return Ok(None);
    };
    if params.is_empty() {
        return Ok(None);
    }
    let exe = std::env::current_exe()?;
    let Some(exe) = exe.to_str() else {
        return Ok(None);
    };
    ensure!(
        !exe.chars().any(char::is_control),
        "invalid executable path"
    );
    let new = shlex::try_join(
        [exe, "skills", *verb]
            .into_iter()
            .chain(params.iter().copied()),
    )?;
    Ok(Some(new))
}
